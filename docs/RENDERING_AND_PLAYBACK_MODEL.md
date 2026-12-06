# Rendering and Playback Model

## Purpose and scope

SPIVAC should let a composer hear source material, audition transformed
spectra, and render results without changing the source analysis. This
document proposes playback and rendering architecture; it does not implement a
renderer or promise that additive synthesis reconstructs the original audio.

It builds on [DOMAIN_MODEL.md](DOMAIN_MODEL.md),
[NON_DESTRUCTIVE_EDITING_MODEL.md](NON_DESTRUCTIVE_EDITING_MODEL.md), and
[COMPUTATION_AND_CACHING_MODEL.md](COMPUTATION_AND_CACHING_MODEL.md).
The non-destructive graph and caching contracts take precedence over older
mutable-data sketches. Analysis and Hungarian tracking stay unchanged and
are never triggered implicitly by playback or rendering.

## Architectural overview

```text
                          immutable session / project revision
                              |                       |
                  source audio reference        layer output graph
                              |                       |
                  decode / seek / resample    computed spectral view
                              |                       |
                              |                render plan + settings
                              |                       |
                              |              additive / future renderer
                              +-----------+-----------+
                                          |
                             optional mix / A-B routing
                                          |
                              bounded output audio blocks
                               /                     \
                     device playback              offline file
                            |
                 transport / source-time mapping
```

The renderer consumes a **computed view of a specific graph revision**, not
mutable analysis frames or a specific analysis backend. Synthesis creates
audio; it does not modify the graph or replace the analysis. Original audio
can be played independently of the transformed layer. A frozen spectral
frame is a static sound source, not a literal indefinitely frozen segment of
the original waveform.

## 1. Original-audio playback

- **Musical strengths:** Hear the actual recording, including transients,
  noise, room sound and articulation; locate promising moments and compare
  spectral source material with its context.
- **Architectural implications:** Decode and stream the referenced source,
  with seek, stop, loop and a cursor mapped to analysis time. Playback does
  not depend on synthesis and does not apply spectral graph edits.
- **Computational cost:** Approximately linear in samples and channels,
  plus decoding and any resampling. Streaming memory is bounded by the
  decoder and playback buffers, rather than file duration. Actual cost depends
  on format and device.
- **Required data:** `AudioSource` reference, source-content identity, decoded
  sample rate/channel layout, playback range, transport position and an
  explicit mapping between source samples and analysis timestamps.
- **Domain compatibility:** Uses the existing source and `PlaybackState`;
  it never mutates the immutable `Analysis`. A missing or changed linked
  source is reported; existing saved analysis remains usable for synthesis.

**Limitation:** An “original” button plays original audio, not the
transformed spectrum. Original audio cannot independently mute or transpose
analysis partials without a separate processing or resynthesis method.

## 2. Frozen-frame additive synthesis

- **Musical strengths:** Turn a moment into a sustained spectral chord,
  directly hear transposition, filtering, quantization and amplitude edits,
  and compare variations before building larger compositions.
- **Architectural implications:** Evaluate a frozen layer at a specific
  project revision, then construct a bounded oscillator plan from its partials.
  Sustain is controlled by an envelope and audition duration. Transformations
  and render preparation happen outside the real-time audio callback.
- **Computational cost:** Roughly proportional to active partials times
  output samples; preparation scales with the number of partials. Memory is
  proportional to oscillator state plus bounded output buffers, not the audio
  file length. There is no assumed performance guarantee.
- **Required data:** The evaluated partial IDs, frequencies and amplitudes;
  optional phase with known semantics; sample rate, phase policy, gain,
  envelope, duration and a channel-routing policy.
- **Domain compatibility:** A freeze graph node already yields a static
  computed view. A rendering request refers to the layer output/revision and
  settings; it does not need a mutable `FrozenFrame` or a change to `Partial`.

The result is a sinusoidal interpretation of detected peaks. It can be
musically useful even if the source is noisy or inharmonic, but it does not
reproduce untracked noise, transients, or the original waveform.

### Frozen synthesis semantics

For each audible partial, maintain oscillator phase continuously while
producing a sine at the evaluated frequency and amplitude. Use a short
configurable attack and release to avoid discontinuities at start, stop and
preview replacement. Preserve phase continuity for retained identities during
parameter updates when feasible; crossfade old and new prepared plans when
identities or topology change. Do not equate smooth transitions with exact
waveform reconstruction.

The analysis model permits missing phase. The Phase 2 default should be a
documented deterministic initial-phase policy independent of analysis phase,
with any seed and algorithm version retained in render settings. A compatible
analysis phase may be used only when its reference time, window convention,
channel and calibration are explicitly known; an FFT-bin phase is not
automatically an oscillator phase at an arbitrary playback start. A different
phase policy is an explicit render choice, not a silent change to analysis.

Analysis amplitudes may be relative or window-dependent. Their scale must be
declared by analysis provenance or an adapter; do not assume every stored
amplitude is a calibrated PCM peak. Use a documented conservative monitor
gain and meter the summed result. An explicit output-gain or peak-management
policy is required because many sinusoids can sum above full scale. Report
clipping or the use of limiting/normalization; do not silently alter the
relative partial amplitudes or claim equal loudness to the original recording.

Non-finite or non-positive frequencies and invalid amplitudes are errors.
At a given output sample rate, frequencies at or above Nyquist cannot be
represented by this sine renderer: exclude them under an explicit documented
policy and report the count, or reject the request. Never fold them into
audible aliases silently. Empty spectra produce a valid silent result.

## 3. Trajectory-based additive synthesis

- **Musical strengths:** Hear evolving gestures, glissandi, vibrato and
  time-varying edits; transform a fragment while retaining the temporal
  structure represented by tracked observations.
- **Architectural implications:** Evaluate a time-varying layer view and
  build time-indexed oscillator controls from its trajectories. Maintain
  oscillator state over audio blocks; handle selection, automation, gaps,
  births, deaths and time mapping explicitly. Render in bounded windows,
  subject to each graph operation's declared dependency footprint.
- **Computational cost:** Roughly proportional to active partials times
  output samples, plus trajectory lookup, interpolation and graph
  evaluation. The active partial count varies over time. Preparation and
  caching can reduce repeated work but do not change the core scaling.
- **Required data:** Track/element IDs, observation timestamps, frequency and
  amplitude values, optional phase semantics, selection and graph revision,
  interpolation and gap rules, render time range, and output settings.
- **Domain compatibility:** Uses existing immutable observations and
  Hungarian-linked trajectories as evidence; identity-preserving graph
  transformations carry their IDs forward. It does not interpret tracks as
  guaranteed voices or demand a new analysis model.

Interpolate frequency and amplitude between adjacent valid observations using
explicitly versioned rules; integrate frequency into oscillator phase rather
than resetting phase at each analysis frame. Apply a short envelope at track
birth/death. A tracked gap must not silently become invented observations:
the initial policy should fade out at the last observation and fade in at the
next. Optional future interpolation across a bounded gap must be an explicit
render policy and should not alter the underlying trajectory.

Phase is optional, and even available phases may be incompatible across
windows or transformed frequencies. The baseline uses continuous oscillator
phase under the chosen initial-phase policy rather than promising phase-
accurate reconstruction. Better phase handling can be added as a renderer
capability after its reference conventions and audible benefit are validated.

## 4. Hybrid playback models

- **Musical strengths:** Compare original sound with synthesized edits, layer
  a spectral chord over its source, or combine transformed trajectories
  with other layers. Such combinations encourage exploration rather than
  implying one objectively correct reconstruction.
- **Architectural implications:** Route original audio and one or more
  rendered spectral layers as distinct sources through a mixer or A/B switch.
  Each route has explicit gain, time mapping and source/graph revision.
  Alignment, latency, channel routing and transition policy become important.
- **Computational cost:** Sum of source decoding, each active synthesis path
  and mixing. Additional memory is bounded by active streams and buffers if
  processing is streamed.
- **Required data:** References to source audio and rendered layers, mix
  gains/routing, transport mapping, output format, and comparison mode.
- **Domain compatibility:** Existing layers, source references and
  `PlaybackState` supply the identities; routing/mix settings are separate
  playback or render settings, not mutations of analysis or transformations.

Initial hybrid means **explicitly layering or switching** source audio and
additive output. It does not mean replacing chosen partials inside the
original recording. Naively adding synthesized partials to the original
duplicates some energy; subtracting estimated partials can produce artifacts
and requires a separate residual/phase-alignment design. Residual-based
resynthesis is a future research option, not a Phase 2 guarantee.

## 5. Offline rendering

- **Musical strengths:** Produce a stable audio artifact for composing in
  other tools, compare variants, and render material longer or denser than a
  device can synthesize interactively.
- **Architectural implications:** A render job captures an immutable project
  revision, graph output(s), time range and complete settings. It evaluates
  and synthesizes into a file in bounded blocks, independently of the
  current transport or later edits.
- **Computational cost:** Proportional to rendered sample count, active
  partials and graph work; no real-time deadline, but long durations can
  require significant CPU and disk. Memory can remain bounded with streamed
  output and correct state across blocks.
- **Required data:** A versioned render request, exact inputs and settings,
  finite output duration/range, output sample rate and channels, encoding,
  destination, and job status/provenance.
- **Domain compatibility:** A render artifact is derived output, not a new
  analysis or an implicit session edit. Export can reference its originating
  revision without modifying that revision.

For a frozen spectrum, duration is an explicit render setting; the source
frame does not determine it. A trajectory render needs a finite range and
declared handling at boundaries. Write to a temporary output and publish only
after a successful finalization; cancellation or failure must not present a
truncated file as a completed export. Report destination conflicts, missing
assets, invalid settings and I/O errors; require an explicit overwrite
decision. A basic WAV export is a practical first format, with encoding and
sample rate recorded in the request.

## Recommendation by phase

### Phase 2: Hear a frozen composition

1. Provide original-audio playback with a synchronized analysis cursor.
2. Provide additive audition of a single frozen layer, including the result
   of freeze, transpose, filter and scale quantization. Support comparison of
   its baseline and transformed versions using the same synthesis settings.
3. Offer finite-duration offline WAV rendering of that frozen result using the
   same synthesis semantics as the audition, subject to the explicitly
   recorded output rate, channel and envelope settings.
4. Evaluate edits away from the callback, use a conservative gain policy,
   smooth transitions, and report missing source assets, unsupported data,
   Nyquist exclusions, device errors and export failures.

Phase 2 does **not** require trajectory resynthesis, residual separation,
original-plus-synth mixing, multi-layer mixing, phase-perfect reconstruction
or a sophisticated synthesis engine. Hungarian tracking still belongs in
Phase 2 analysis; using it for trajectory playback is a separate capability.
Original playback and frozen audition should be clearly distinguished. The
goal is to make the transformations audible, not to make a sinusoidal
reconstruction sound identical to speech.

### Phase 3: Hear motion and compare context

Add trajectory-based additive playback and offline rendering, with explicit
interpolation and gap behavior. Add original-versus-synthesis switching and,
if useful in testing, basic original-plus-synthesis and layer mixing with
independent gains and alignment. Prioritize operations composers actually
want to audition; defer residual models and advanced phase handling unless
listening tests demonstrate a need.

### Long term: Pluggable compositional rendering

Define renderer capabilities around static spectra, temporal spectral views
and optional original-audio references. Additional renderers might support
residual/noise layers, alternate oscillators, morphs, spatial routing,
granular synthesis or external synthesis export. They consume the same
versioned graph results and report supported material kinds and settings.
They must not impose their own analysis representation on the domain model.
Add mixing, automation and render scheduling as independent composition and
playback services rather than embedding them in analysis objects.

## Playback and render contracts

The following are conceptual structures, not implementation types:

| Structure | Responsibilities |
| --- | --- |
| `PlaybackState` | Playing/stopped state, mode, source or layer target, cursor, optional loop and speed, and current device status. A cursor update is transient and need not create project history. |
| `RenderRequest` | Immutable project revision and output node(s), source reference where relevant, requested mode/range/duration, renderer version and complete settings. |
| `RenderSettings` | Sample rate, channels/routing, gain/peak policy, envelope, phase/seed policy, interpolation/gap policy when applicable, and encoding for export. |
| `RenderPlan` | Validated, prepared immutable spectral controls and mappings for an exact request. It may be cached; it is not the session's source of truth. |
| `OscillatorState` | Runtime phase and envelope state keyed by rendered element identity; bounded by active partials and never stored in `Analysis`. |
| `RenderJob` / `RenderArtifact` | Job progress, cancellation and errors; on success, destination and provenance for an exported file. |
| `TransportMapping` | Explicit relation among output time, source sample position and analysis timestamps, including offset, speed and any applicable resampling/latency information. |

These are renderer/playback service objects. They extend the domain model's
`PlaybackState` concept without requiring analysis or transformation graph
redesign. If users later save routing or render presets, store versioned
settings in the session; do not save callback oscillator state as project
truth.

### Time, synchronization and comparison

- Original playback maps source sample position to analysis timestamps using
  stored source and analysis timing provenance. The frame convention
  (start/center and any analysis offset) must be explicit; do not assume an
  FFT window's center without recording it. If that provenance is unavailable,
  report that precise alignment is unavailable rather than guessing.
- The displayed cursor follows the estimated **audible** source position,
  accounting for reported device buffering/resampling delay where available.
  Device APIs may expose only an estimate: report/handle unknown latency
  rather than claiming sample-accurate synchronization on every platform.
- A trajectory maps output time to its source/analysis time by explicit range,
  placement and speed. A frozen layer stays anchored to its resolved source
  frame while its synthesized sustain has its own output clock.
- “Baseline vs transformed” compares two spectral views with identical
  renderer settings. “Original vs transformed” compares the actual source
  with a synthetic interpretation. For a freeze, an original comparison
  must specify a source excerpt and alignment; there is no equivalent
  infinite original frozen frame. Neither comparison promises equal loudness
  or a null when untransformed.
- Seeking, looping and speed changes invalidate any affected transport
  mapping and require explicit oscillator reinitialization or deterministic
  state restoration. Crossfade at loop or mode-switch boundaries where
  appropriate; the phase/seek policy is part of the render semantics.

## Real-time execution and caching

The control side captures a graph revision, evaluates the required computed
view, validates parameters and prepares bounded render data. Device callbacks
consume already-prepared controls and write audio blocks; they must not
decode files, read disk, evaluate the graph, allocate, wait on locks, run
analysis, invoke UI/IPC, or reclaim large replaced plans. Reclamation happens
outside the callback. Playback of original audio uses a separate
bounded producer buffer filled outside the callback.

Rapid edits produce generation-tagged preview requests as defined in the
caching model. Install a new prepared plan only if it still matches the
current request. Handle superseded work without publishing stale audio.
Switch or crossfade plans at a safe block boundary; oscillator state may be
transferred only when element identity and policy permit it. On underrun,
device loss or unsupported format, report the condition and safely stop or
output a bounded silence while recovery is handled outside the callback; do
not pretend playback succeeded.

Computed spectral views, render plans and optional rendered blocks are
disposable caches. Their keys include the complete graph/selection dependency
key plus renderer version, rate, channel layout, time scope, phase and random
seed policy, envelopes, gain, interpolation/gap rules, and any relevant
source identity or timing settings. For trajectory audio, a block additionally
depends on its initial oscillator state or a reproducible state checkpoint:
the same time range with different incoming phase is not the same cache key.
If that state is unavailable, render sequentially from a valid checkpoint
rather than reusing an incorrect block. Cache eviction may cause graph
reevaluation or audio rerendering, never hidden analysis.

Offline and real-time modes should share the same rendering semantics where
settings match. Block size must not change the intended result, apart from a
documented numerical tolerance. The device may require another sample rate
or channel format; conversion and its timing consequences must be explicit.

## Cost and resource planning

For an illustrative 48 kHz mono output with 100 active partials, direct
additive synthesis evaluates about 4.8 million oscillator-sample contributions
per second. This is an operation count, **not** a CPU-time benchmark: sine
implementation, interpolation, hardware, buffering and thread scheduling all
matter. Original decoding and mixing add separate work. Profiling on supported
platforms determines practical limits; do not silently drop partials to meet
a guessed threshold. If a budget requires a partial limit, make the policy
explicit and report the reduction.

Rendering an hour should not require an hour of PCM in RAM. Stream bounded
blocks, retain the oscillator and interpolation state needed between blocks,
and respect the graph's global or trajectory-wide dependencies. Bound
concurrent render jobs and device buffers separately from spectral caches.
Any offline peak normalization requiring a whole-range maximum needs a
declared two-pass process or another explicit strategy; it cannot safely be
inferred from a single early block.

## Validation and open decisions

Before setting performance targets, test original playback and frozen
synthesis on Windows, macOS and Linux, including device sample-rate changes
and long files. Measure preview latency, underruns, rendering throughput,
peak memory and actual active partial counts. The existing Rust application
declares CPAL for audio I/O; evaluate its device behavior and platform
requirements rather than assuming a particular latency or backend setup.

Required checks:

- Original playback seeks and aligns with stored analysis timing; missing or
  changed source files are explicit errors.
- Frozen single-tone, silence, multiple-partial, filtering, transposition and
  quantization cases produce expected audible frequencies and relative
  amplitudes within declared tolerance, without modifying analysis.
- Attack/release, parameter replacement and stop/loop transitions do not
  introduce unintended discontinuities; gain/limiting and Nyquist handling
  are observable and deterministic.
- Trajectory interpolation honors timestamps, births, deaths and gaps;
  continuous phase and block-boundary behavior match an uninterrupted render
  under the same settings.
- Rapid edit, branch switch, cancellation and cache eviction cannot publish
  stale sound or start an analysis job. Real-time and offline output agree
  under matching semantics and numerical tolerance.
- Export has the requested duration/range and format, and cancellation,
  overwrite conflicts and I/O errors do not leave a success-shaped artifact.

Open decisions include calibrated amplitude conventions, default phase and
gain values, oscillator limits, supported file encodings, loop/speed
semantics, saved routing/presets, and how much original-plus-synth mixing
composers actually need. Resolve these with listening tests and platform
measurements, not claims of reconstruction accuracy.
