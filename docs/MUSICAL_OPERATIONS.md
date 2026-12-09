# SPIVAC Musical Operations: Compositional Capabilities

## Overview

This document defines **what SPIVAC does as a compositional instrument**, independent of how analysis is performed.

Each operation specifies:
1. **Musical Purpose** - Why a musician would want this
2. **Data Requirements** - What analysis data must exist
3. **Transformation Logic** - How the operation changes the data
4. **UI/Interaction** - How the user invokes it
5. **Domain Model Impact** - What structures this requires or reveals

**Core Philosophy**: Analysis generates raw material. **Operations are the product.**

**Phase 2 tracking decision**: Hungarian assignment and time-indexed partial
trajectories are foundational compositional infrastructure. Tracks are
inferred evidence from observations, not automatically musical objects or
guaranteed voices. Musical objects and selections can use that evidence
without depending on the analysis backend. See
[the tracking contract](PHASE2_ARCHITECTURE_REVISION.md#tracking-contract).

### Track Selection and Extraction

`AnalysisStore::select_track` and `select_tracks` create captured track
selections scoped to one analysis. Track sets are deduplicated; an empty set
selects no observations, and unknown track IDs are errors. Existing graph
`Filter` operations with `KeepSelected` apply these selections to produce the
observation subset.

`AnalysisStore::freeze_track` captures the selected track's exact observation
IDs, scoped to its source analysis. The resulting captured observation
selection can be saved and used by later graph operations; new observations or
analyses do not expand that frozen set. These are references to analysis
evidence, not inferred notes, voices, instruments, or other musical objects.

### Observation Filtering

Live `FrequencyRange` and `AmplitudeThreshold` observation selections are
evaluated by the existing graph `Filter` operation. Frequency bounds are
inclusive, and amplitude filtering retains observations whose amplitude is at
least the configured minimum. A filter can follow a captured track or frozen
observation selection by anchoring its selection to the preceding graph node.

### Observation Frequency Transformations

The graph `FrequencyTransform` operation changes observation frequencies
without changing amplitudes, phases, timestamps, track references, selection
membership, or provenance. It can apply to all observations or to an existing
selection:

- **Additive:** `f' = f + delta_hz`; the delta may be positive or negative.
- **Multiplicative:** `f' = f * ratio`; the ratio must be positive and finite.
- **Multiplicative around a pivot:** `f' = pivot_hz + (f - pivot_hz) * ratio`;
  the ratio must be positive and finite, and the pivot finite and non-negative.
- **Exponential:** for a positive pivot, `f' = pivot_hz * (f / pivot_hz)^exponent`;
  the finite pivot remains fixed. At a zero pivot, use the SPIVAC 2018 power
  formula `f' = f^exponent`. The exponent must be positive and finite; `1` is
  identity.
- **Invert:** `f' = pivot_hz^2 / f`; the positive, finite pivot remains fixed.

Non-finite or non-positive resulting frequencies are rejected. The operation
uses the existing graph evaluation and session serialization; it adds no
analysis, tracking, or musical interpretation.

#### Future FrequencyTransform Extension: Polynomial Mapping

**Status: Deferred / Future Feature — Not Implemented.**

Polynomial mapping is a future extension of `FrequencyTransform`. It operates
directly on observation frequencies and, unlike `HarmonicStretch`, does not
require harmonic analysis. Its proposed form is nonlinear spectral warping
around a pivot frequency:

```text
x = frequency_hz - pivot_hz
frequency_hz' = pivot_hz + a1*x + a2*x² + a3*x³ + ...
```

Potential API:

```rust
Polynomial {
    pivot_hz: f64,
    coefficients: Vec<f64>,
}
```

Potential uses:

- Nonlinear spectral warping
- Bell-like spectra
- Inharmonic timbres
- Asymmetric frequency distortion
- Custom spectral-space composition

Classification:

- `FrequencyTransform`: ✓ Polynomial Mapping
- `HarmonicStretch`: ✗ Polynomial Mapping

Polynomial mapping acts directly on frequency and assumes no harmonic series,
fundamental frequency, or harmonic numbering.

### Scale Quantization

The graph `QuantizeToScale` operation snaps an observation to its nearest
degree only when the logarithmic pitch distance is within `tolerance_cents`.
Scale degrees repeat by octave from `root_frequency_hz`; ties resolve to the
lower frequency. A zero tolerance is valid, and observations outside the
tolerance are left unchanged. Only frequency changes; amplitudes, phases,
timestamps, IDs, track references, selections, and provenance are preserved.

Built-in scale intervals, in cents from the root, are:

- **Chromatic 12-TET:** `[0, 100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1100]`
- **Chromatic 24-TET:** `[0, 50, 100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800, 850, 900, 950, 1000, 1050, 1100, 1150]`
- **Major:** `[0, 200, 400, 500, 700, 900, 1100]`
- **Natural minor:** `[0, 200, 300, 500, 700, 800, 1000]`
- **Pentatonic major:** `[0, 200, 400, 700, 900]`
- **Pentatonic minor:** `[0, 300, 500, 700, 1000]`

The root must be finite and positive; tolerance must be finite and
non-negative. Quantization can be scoped to an existing selection and is
evaluated and persisted as a regular graph operation.

### Harmonic Stretch

The graph `HarmonicStretch` operation applies a frequency change relative to
an explicitly supplied `fundamental_hz`:

```text
harmonic_number = frequency / fundamental_hz
new_harmonic_number = 1 + (harmonic_number - 1) * ratio
new_frequency = fundamental_hz * new_harmonic_number
```

The fundamental remains fixed. A ratio of `1` is identity; ratios above `1`
expand harmonic spacing, and ratios between `0` and `1` compress it. Both
`fundamental_hz` and `ratio` must be finite and positive; non-finite or
non-positive results are rejected. The operation can be scoped to an existing
selection and changes no observation data other than frequency. It does not
detect or classify harmonics.

### Desktop UI Integration

The desktop UI can apply these evaluator operations to every observation of
any selected material. Alternatively, a selected time/frequency rectangle is
represented by an `ExtractRegion` graph input, followed by the chosen
transformation. Either result is persisted as a derived material and exposed
in the Material Browser; exposure settings do not limit the transformation.

The current dialogs expose Additive, Multiplicative, and Exponential Frequency
Transform; Major, Natural Minor, Chromatic 12-TET, Pentatonic Major, and
Pentatonic Minor scale quantization; and Harmonic Stretch. Multiplicative and
Exponential modes expose an editable pivot, both defaulting to 0 Hz.
Quantize To Scale maps the selected C-B root at
octave 4 to frequency and currently supplies a fixed 100-cent tolerance. The
backend also supports Chromatic 24-TET, but that option is not currently
exposed by the dialog.

Freeze audition evaluates the frame nearest the playhead through the existing
Freeze evaluator, renders its observations and shows a transient canvas overlay.
It does not persist the Freeze node. Extract Frame separately
persists a marked Freeze node as a zero-duration material, retaining its input,
resolved frame time and name without duplicating observations. While Freeze is active,
Left and Right audition adjacent distinct frames, including after the sound
ends. Static materials can use the same frequency, scale and harmonic
transforms without a region.

Material audition passes evaluator output to one offline additive renderer.
At 48 kHz it interpolates tracked frequencies and amplitudes between temporal
frames, applies 20 ms fades to entering and leaving voices, and renders static or
single-frame material for two seconds. Frequencies at or above Nyquist are
omitted. A 20 ms attack/release and peak normalization to 0.8 prevent boundary
clicks and clipping; silence remains silent. The mono PCM buffer is played by
the desktop WebView's Web Audio device, independently of the evaluator and
renderer. Replacing audio crossfades over 20 ms; exposure changes preserve the
current temporal playback position. It is an approximation, not reconstruction
of the source recording.

Harmonic Exposure is a view and audition preference, not a graph operation.
It ranks tracked partials independently in each frame by amplitude, then lower
frequency, with stable identities breaking remaining ties. The exposure count
limits simultaneous partials, not distinct tracks across the material.
Untracked temporal observations are excluded. Static materials retain
observation ranking by the same criteria. The same per-frame selection filters
the canvas, audition, and Freeze without changing the evaluated material or
its persisted data.

---

## Foundational Operations

### 1. Spectral Freeze

**Musical Purpose**: Isolate a moment in time, examine it, transform it without time dependencies.

**Data Requirements**:
- Single SpectralFrame
- Partial frequency, amplitude, phase

**Transformation Logic**:
```
FrozenFrame {
    original_frame: SpectralFrame,
    partials: Vec<FrozenPartial>,  // Can be edited independently
    operations: Vec<TransformOperation>,
}

FrozenPartial {
    id: PartialId,
    frequency_hz: f32,              // Editable
    amplitude: f32,                 // Editable
    phase_radians: Option<f32>,     // Editable
    original_index: usize,          // Reference to source
    source_track_id: Option<TrackId>, // Preserve trajectory provenance when available
}
```

**User Interaction**:
1. Load audio → analyze
2. Scrub timeline, click "Freeze"
3. Frozen frame appears in separate panel
4. Can edit each partial's frequency/amplitude directly
5. Changes are non-destructive (linked to original)

**Domain Model Impact**:
- Requires FrozenFrame type (snapshot with editing capability)
- Frozen frames are persistent (saveable part of Session)
- Frozen frame can spawn new Analysis objects (render frozen state)

---

### 2. Frequency Transposition

**Musical Purpose**: Shift all partials up/down by fixed Hz or ratio.

**Data Requirements**:
- Analysis or FrozenFrame
- Target transposition amount (Hz or ratio or semitones)

**Transformation Logic**:
```
TransformOperation::Transpose {
    amount: TranspositionAmount,
    target_regions: Vec<RegionId>,  // Which partials to transpose
}

pub enum TranspositionAmount {
    Hertz(f32),                     // Shift by fixed Hz
    Ratio(f32),                     // Multiply frequencies
    Semitones(f32),                 // Musical interval
    Cents(f32),                     // Fine tuning
}

// Apply to Analysis:
for frame in &analysis.frames {
    for partial in &frame.partials {
        partial.frequency_hz *= ratio;  // or += hertz, etc.
    }
}
```

**User Interaction**:
1. Select region or partial group
2. Enter transposition (dropdown: Hz / ratio / semitones / cents)
3. Enter amount
4. Preview plays transposed audio
5. Apply creates new Transformation

**Domain Model Impact**:
- Transformation.amount field should support multiple units
- Requires inverse operation for undo/redo
- Needs region selection (which partials to transpose)

---

### 3. Harmonic Stretching / Compression

**Musical Purpose**: Expand or compress the harmonic series (stretch/squeeze overtones).

**Data Requirements**:
- Partial observations; tracking supports consistent edits over time
- Fundamental frequency detection (or user specification)
- Stretch/compression ratio

**Transformation Logic**:
```
TransformOperation::HarmonicStretch {
    fundamental_hz: f32,           // F0 reference
    ratio: f32,                    // 1.0 = no change
                                   // 1.5 = stretch 50%
                                   // 0.5 = compress 50%
}

// Algorithm:
for frame in &analysis.frames {
    for partial in &frame.partials {
        harmonic_number = partial.frequency_hz / fundamental_hz;
        stretched_harmonic = 1.0 + (harmonic_number - 1.0) * ratio;
        partial.frequency_hz = fundamental_hz * stretched_harmonic;
    }
}
```

**User Interaction**:
1. Detector finds F0 (or user enters manually)
2. Slider for stretch ratio (0.5 to 2.0)
3. Preview plays stretched spectrum
4. Apply to region

**Domain Model Impact**:
- Tracking supports consistent time-spanning edits; harmonic numbers can also
  be estimated from individual frequencies and an F0 reference
- Requires F0 detection (or user input field)
- Transformation needs to store both original and stretched version

**Musical Example**:
- Harmonic stretching on trombone = more "horn-like"
- Compression on voice = more "whisper-like"

---

### 4. Partial Filtering (Selective Removal)

**Musical Purpose**: Remove specific partials or partial ranges to thin/change tone.

**Data Requirements**:
- Analysis
- Filter criteria (frequency range, amplitude threshold, indices, pattern)

**Transformation Logic**:
```
TransformOperation::FilterPartials {
    criteria: FilterCriteria,
}

pub enum FilterCriteria {
    FrequencyRange { min_hz: f32, max_hz: f32 },
    AmplitudeThreshold { min: f32 },
    PartialIndices { indices: Vec<usize> },
    HarmonicNumbers { keep: Vec<usize> },  // Keep only harmonics 1, 3, 5
    Pattern { pattern: String },            // Regex? Or predefined patterns
}

// Apply:
for frame in &analysis.frames {
    frame.partials.retain(|p| {
        match criteria {
            FrequencyRange { min_hz, max_hz } => {
                p.frequency_hz >= min_hz && p.frequency_hz <= max_hz
            }
            HarmonicNumbers { keep } => {
                harmonic_number = (p.frequency_hz / f0).round() as usize;
                keep.contains(&harmonic_number)
            }
            // ...
        }
    });
}
```

**User Interaction**:
1. Visualize all partials
2. Select filtering strategy (preset or custom range)
3. Preview plays filtered spectrum
4. Apply

**Domain Model Impact**:
- FilterCriteria enum supports multiple selection methods
- Needs harmonic number calculation
- Filtered Analysis is new object (non-destructive)

**Musical Examples**:
- Keep only odd harmonics = square-wave-like
- Remove everything above 500 Hz = hollow, filtered
- Keep harmonics 1,2,3,5,7 = bell-like

---

### 5. Probabilistic Partial Selection

**Musical Purpose**: Randomly select subset of partials for variety, stochastic composition.

**Data Requirements**:
- Analysis
- Selection probability or count

**Transformation Logic**:
```
TransformOperation::RandomSubset {
    keep_count: usize,  // Keep top N by amplitude
    probability: f32,   // Or: keep each partial with P probability
}

// Apply:
let mut rng = Rng::new();
for frame in &analysis.frames {
    if keep_count {
        frame.partials.sort_by_key(|p| OrderedFloat(p.amplitude));
        frame.partials.truncate(keep_count);
    } else {
        frame.partials.retain(|_| rng.gen_bool(probability as f64));
    }
}
```

**User Interaction**:
1. Load analysis
2. Set either: "keep top N" or "keep with probability P%"
3. Click "Randomize" button (each click generates new random subset)
4. Apply to create variation
5. Create multiple versions with same probability (for ensemble effect)

**Domain Model Impact**:
- RandomSubset operation needs seeding for reproducibility
- May generate multiple outputs (batch randomization)

---

### 6. Scale Quantization

**Musical Purpose**: Map partials to nearest notes in a specified scale/tuning.

**Data Requirements**:
- Analysis
- Scale definition (note frequencies or intervals)
- Tolerance (how far to snap)

**Transformation Logic**:
```
TransformOperation::QuantizeToScale {
    scale: Scale,
    tolerance_cents: f32,
    reference_frequency: f32,  // A4 = 440, etc.
}

pub struct Scale {
    name: String,
    intervals: Vec<f32>,  // Cents from root
}

// Apply:
for frame in &analysis.frames {
    for partial in &frame.partials {
        midi_value = freq_to_midi(partial.frequency_hz);
        nearest_midi = find_nearest_scale_degree(midi_value, scale);
        
        midi_cents_diff = (nearest_midi - midi_value) * 100.0;
        if midi_cents_diff.abs() <= tolerance_cents {
            partial.frequency_hz = midi_to_freq(nearest_midi, reference_frequency);
        }
    }
}
```

**User Interaction**:
1. Load analysis
2. Choose scale (dropdown: major, minor, pentatonic, 12-TET, Pythagorean, just intonation, custom)
3. Set tolerance (how far partials can drift before snapping)
4. Preview plays quantized version
5. Apply

**Domain Model Impact**:
- Scale type becomes a reusable value object
- Needs pitch representation supporting multiple tuning systems
- Transformation stores scale parameters

**Musical Examples**:
- Quantize to major scale = tonal, singable
- Quantize to pentatonic = more forgiving
- Quantize to just intonation = complex but pure

---

### 7. Temperament Mapping

**Musical Purpose**: Reinterpret partials in different tuning systems (12-TET → just intonation, etc.).

**Data Requirements**:
- Analysis
- Target temperament
- Fundamental/reference frequency

**Transformation Logic**:
```
TransformOperation::RemapTemperament {
    source_temperament: Temperament,
    target_temperament: Temperament,
    fundamental_hz: f32,
}

pub enum Temperament {
    Equal12TET,
    PythagoreanComma,
    JustIntonation,
    MeantoneTemperament,
    Custom(Vec<f32>),  // Cents
}

// Algorithm:
for frame in &analysis.frames {
    for partial in &frame.partials {
        midi_value = freq_to_midi_in_temperament(partial.frequency_hz, source);
        new_frequency = midi_to_freq_in_temperament(midi_value, target, fundamental_hz);
        partial.frequency_hz = new_frequency;
    }
}
```

**User Interaction**:
1. Load analysis
2. Choose source temperament (what analysis assumes)
3. Choose target temperament
4. Enter fundamental frequency
5. Preview plays remapped version
6. Apply

**Domain Model Impact**:
- Requires Temperament enum
- Pitch representation must be temperament-aware
- Need conversion functions between temperament systems

---

### 8. Harmonic Re-voicing

**Musical Purpose**: Map partials to different harmonic series (change timbral character).

**Data Requirements**:
- Analysis
- Target harmonic series definition
- Mapping strategy (keep count, keep pattern, by amplitude)

**Transformation Logic**:
```
TransformOperation::ReVoice {
    target_harmonic_series: Vec<f32>,  // Relative to fundamental
    mapping: VoiceMapping,
}

pub enum VoiceMapping {
    KeepIndices,        // 1st partial → 1st harmonic, etc.
    ByAmplitude,        // Strongest → 1st harmonic, etc.
    ByFrequency,        // Closest frequency match
}

// Algorithm (ByAmplitude):
let mut partials = frame.partials.clone();
partials.sort_by_key(|p| OrderedFloat(-p.amplitude));

for (i, partial) in partials.iter_mut().enumerate() {
    if i < target_harmonic_series.len() {
        harmonic_ratio = target_harmonic_series[i];
        partial.frequency_hz = fundamental_hz * harmonic_ratio;
    }
}
```

**User Interaction**:
1. Load analysis
2. Choose target timbre from presets (bell, clarinet, saxophone, etc.)
   or define custom harmonic series
3. Choose mapping strategy
4. Preview plays re-voiced spectrum
5. Apply

**Domain Model Impact**:
- Requires Timbre or HarmonicSeries type
- Needs harmonic series database
- Transformation stores both source and target series

**Musical Examples**:
- Voice → bell harmonics = ethereal
- Voice → bell → clarinet = timbral journey

---

### 9. Spectral Region Extraction

**Musical Purpose**: Extract a contiguous region (time + frequency) as new independent Analysis object.

**Data Requirements**:
- Analysis
- Time range (start_seconds, end_seconds)
- Frequency range (min_hz, max_hz)

**Transformation Logic**:
```
Transformation::ExtractRegion {
    time_start_seconds: f64,
    time_end_seconds: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
}

// Evaluate the graph node, then materialize it:
let extracted = evaluator.extract_region(node_id, new_analysis_id)?;
```

The graph operation retains frames whose timestamps are within the inclusive
time bounds and observations whose frequencies are within the inclusive
frequency bounds. Matching frames are retained even when the frequency filter
leaves them empty. Empty results are valid. Materialization creates a normal
persistable `Analysis`; its local frame indices are consecutive, while source
sample indices, timestamps, observations, and valid track references are
preserved. Track IDs are retained only when referenced by an extracted
observation.

The caller adds the returned analysis and chunk assets to the session, adds a
`Source` node for the new analysis, and saves the session. The extracted
analysis can then be loaded, checked with `AnalysisStore::verify_all()`, and
used by graph operations without re-running analysis on the source audio.

**User Interaction**:
1. Load analysis
2. Scrub to find region of interest
3. Click "Extract Region"
4. Define time range (via UI scrubber)
5. Define frequency range (via UI spectrum display)
6. Click "Extract" → creates new Analysis
7. New Analysis can be transformed independently

**Domain Model Impact**:
- Extracted region is standalone Analysis
- May have different time/frequency range than original
- Enables hierarchical composition (extract from extract)

---

### 10. Track Correspondence

**Status: Implemented.** Track correspondence creates explicit, one-to-one
relationships between tracks belonging to two different persisted analyses.
A match means the trajectories are considered related under the selected
criteria; it does not claim that they are identical, musical notes, or
perceptually equivalent. Tracks remain inferred analysis evidence.

The graph `CreateCorrespondence` operation takes two temporal `Source` nodes
and produces a persisted `CorrespondenceSet`. This works with extracted
analyses by adding each extracted analysis as a source node. The operation
does not modify either analysis, its frequencies, or its amplitudes.

Per-track features are computed from observations:

- Arithmetic mean frequency
- Frequency range (`max_frequency - min_frequency`)
- Duration (`last_timestamp - first_timestamp`)

Candidates are admissible only when their mean-frequency difference is at
most `max_mean_frequency_difference_hz` and their duration ratio is at most
`max_duration_ratio`. Duration ratio is the larger duration divided by the
smaller; two zero-duration tracks have a ratio of `1`, while a zero/non-zero
pair is inadmissible.

Admissible pairs are assigned with Hungarian matching. The normalized cost is
the sum of mean-frequency difference divided by its gate, frequency-range
difference divided by the larger range, and duration-ratio distance from `1`
divided by its gate distance from `1`. A zero mean-frequency gate requires
exactly equal means; a duration-ratio gate of `1` requires equal durations.
The assignment maximizes admissible pair count, then minimizes total cost.
Unmatched tracks are valid and no inadmissible pair is forced.

Each match stores a `confidence_score` derived from normalized cost in the
range `[0, 1]`. It is descriptive metadata only and is not a probability or a
claim of correctness. Correspondence sets and their gates are saved with the
session and validated against the referenced analyses and track IDs.

### 11. Spectral Region Matching

**Status: Implemented.** `CreateRegionMatch` summarizes how two persisted
analyses relate using a saved `CorrespondenceSet`. It takes source and target
analysis nodes plus the graph node that created that set, and produces a
persisted `RegionMatch`. The set must already be in the session; matching
relationships are reused rather than recomputed.

A `RegionMatch` stores the source/target analysis IDs, correspondence-set ID,
the exact matched track references, matched and unmatched track counts, and
descriptive statistics. The average frequency difference is the mean absolute
difference between the paired tracks' arithmetic mean frequencies. The
average duration ratio is the mean of the larger-to-smaller duration ratios;
two zero-duration tracks have a ratio of `1`. Matched duration is the sum of
the shorter duration in each matched pair. Matched observation count includes
observations from both analyses belonging to matched tracks. When there are no
matches, the two averages are `null`, and duration and observation count are
zero.

Empty analyses and fully unmatched analyses are valid. Region matching does
not modify observations, tracks, frequencies, amplitudes, or the correspondence
set. Results are saved in the session and can be evaluated without the original
audio files.

### 13. Spectral Morphing

**Status: Implemented.** `CreateSpectralMorph` consumes two analysis source
nodes and a persisted `RegionMatch`, and materializes a new persistable
analysis. The graph operation requires `morph_amount` in `[0, 1]`; the
RegionMatch must refer to the same ordered source and target analyses. It uses
the recorded track pairs and does not recompute correspondence.

Workflow:

```text
Analysis A → Region Extraction
Analysis B → Region Extraction
Track Correspondence → Spectral Region Matching → Spectral Morph(morph_amount)
```

For `morph_amount = 0` or `1`, the output contains the exact observations and
frames of the source or target, respectively, with fresh observation and track
IDs. For intermediate values:

- Matched tracks interpolate frequency and amplitude linearly. Observations
  are aligned by normalized track position; the output count is the larger of
  the two input track counts, and each track is linearly resampled to that
  count.
- Matched timestamps are linearly interpolated. The output frame timeline is
  the ordered union of input frame timestamps and interpolated timestamps;
  equal timestamps share an output frame. Sample indices are rounded from
  timestamp times the source sample rate.
- Unmatched source and target tracks fade by `1 - morph_amount` and
  `morph_amount`. Untracked observations use the same fade behavior.
- Intermediate phase values are unset; phase is not interpolated. Endpoint
  observations preserve their original phase values.

The output is a normal persisted `Analysis` with `spivac.spectral_morph`
backend metadata and source, target, RegionMatch, amount, and alignment
parameters. It can be saved, loaded, checked with `verify_all()`, and added as
a source node for later graph operations. No WAV file or reanalysis is
required. Endpoint output preserves the selected input's timing metadata;
intermediate output uses the source timing metadata and sample rate.
Correspondence remains descriptive and does not imply track identity or
musical meaning.

Spectral-envelope morphing, polynomial frequency mapping, temperament
mapping, harmonic re-voicing, and modal morphing remain future work.

---

### 12. Partial Trajectory Manipulation

**Musical Purpose**: Reshape how individual partial tracks evolve over time (vibrato, glissando, fade).

**Data Requirements**:
- Analysis with partial tracking
- Partial track ID
- Trajectory operations

**Transformation Logic**:
```
TransformOperation::EditTrajectory {
    track_id: TrackId,
    operations: Vec<TrajectoryEdit>,
}

pub enum TrajectoryEdit {
    AddVibrato {
        rate_hz: f32,
        depth_cents: f32,
        start_time: f32,
        end_time: f32,
    },
    Glissando {
        start_time: f32,
        end_time: f32,
        end_frequency: f32,
    },
    Fade {
        start_time: f32,
        end_time: f32,
        amplitude_curve: Vec<f32>,
    },
    Freeze {
        time: f32,
        duration: f32,
        frequency_hz: f32,
    },
}

// Apply to track:
for edit in operations {
    match edit {
        AddVibrato { rate, depth, ... } => {
            for frame in track.frames_in_range(start_time, end_time) {
                vibrato_offset = depth * sin(2π * rate * frame.timestamp);
                frame.frequency += vibrato_offset;
            }
        }
        // ...
    }
}
```

**User Interaction**:
1. Visualize partial tracks over time (vertical lines connecting frames)
2. Select a track (by clicking)
3. Choose trajectory edit (vibrato, glissando, fade)
4. Define parameters
5. Preview shows edited track
6. Apply

**Domain Model Impact**:
- Partial tracking becomes essential (need track IDs)
- TrajectoryEdit enum supports multiple gestures
- Transformation modifies temporal behavior

**Musical Examples**:
- Add vibrato to sustain = expression
- Glissando between notes = legato
- Fade out tail = control decay

---

### 13. Freeze States

**Musical Purpose**: Create snapshots at multiple time points, then compose from frozen states.

**Data Requirements**:
- Analysis
- Time points for freezing

**Transformation Logic**:
```
pub struct FreezeState {
    id: FreezeStateId,
    analysis_id: AnalysisId,
    timestamp_seconds: f32,
    frame: SpectralFrame,
    metadata: Map<String, String>,
}

// In Session:
pub struct Session {
    // ...
    freeze_states: Vec<FreezeState>,
    // Can compose from multiple frozen frames
}

// New operation:
TransformOperation::ComposeFromFreezes {
    freeze_states: Vec<FreezeStateId>,
    duration_per_state: f32,
    transitions: Vec<TransitionMethod>,
}
```

**User Interaction**:
1. Load analysis
2. Scrub to interesting moment, click "Freeze"
3. Repeat for multiple moments
4. Create composition by sequencing frozen states
5. Add transitions (spectral morphing between states)
6. Render combined composition

**Domain Model Impact**:
- FreezeState is first-class object in Session
- Frozen states can be reused in multiple compositions
- Enables compositional workflows (collect moments, compose later)

---

### 14. Generative Spectral Processes

**Musical Purpose**: Use analysis as seed for algorithmic variation and generation.

**Data Requirements**:
- Analysis
- Generation parameters (seed, rules, density)

**Transformation Logic**:
```
TransformOperation::Generate {
    seed_analysis: AnalysisId,
    generator: GenerativeAlgorithm,
    parameters: Map<String, f32>,
}

pub enum GenerativeAlgorithm {
    RandomWalk {
        step_size_cents: f32,
        probability_new_partial: f32,
    },
    HarmonicExpansion {
        num_additional_harmonics: usize,
        amplitude_falloff: f32,
    },
    SpectrumEvolution {
        rule: String,  // Cellular automaton? L-system?
        iterations: usize,
    },
}

// RandomWalk example:
for frame in result.frames {
    for partial in &frame.partials {
        step = rng.gaussian(0.0, step_size_cents);
        new_freq = partial.frequency_hz * 2^(step / 1200.0);
        
        if rng.gen_bool(probability_new_partial) {
            new_partial = create_new_partial(...);
            frame.partials.push(new_partial);
        }
    }
}
```

**User Interaction**:
1. Load analysis
2. Choose generator (RandomWalk, HarmonicExpansion, etc.)
3. Set parameters
4. Click "Generate" to create new variation
5. Click "Generate" again for different variation (same seed)
6. Apply best version to composition

**Domain Model Impact**:
- Requires GenerativeAlgorithm enum
- Generated Analysis links back to seed Analysis
- Enables composition workflows (many variations → selection)

---

## Composite Operations

These are built from simpler operations:

### Harmonic Reduction
= FilterPartials(KeepHarmonics=[1,2,3,5,7]) + Normalize

### Timbral Bridge
= ReVoice(target=timbre1) + Morph(to ReVoice(target=timbre2))

### Spectral Percussion
= RandomSubset(keep_count=5) + AddVibrato + Fade(0.5s)

### Chord Voicing
= ExtractRegion(freq=100-2000Hz) + QuantizeToScale(scale=major) + ReVoice(target=bell)

---

## Implementation Priorities

### Must-Have (Phase 2)
1. Spectral Freeze ← simplest, enables hands-on editing
2. Frequency Transposition ← fundamental operation
3. Partial Filtering ← immediate timbral control
4. Scale Quantization ← musical alignment

### Should-Have (Phase 4-5)
5. Harmonic Stretching ← tracking supports time-spanning edits
6. Partial Trajectory Manipulation ← gesture-based composition
7. Spectral Region Extraction ← hierarchical composition
8. Freeze States ← compositional building blocks

### Nice-to-Have (Phase 6+)
9. Probabilistic Selection ← variation/ensemble
10. Harmonic Re-voicing ← timbre transformation
11. Temperament Mapping ← advanced tuning
12. Spectral Morphing ← track-interpolated cross-analysis transformation
13. Generative Processes ← algorithmic composition

---

## Domain Model Requirements (Revised)

Based on these operations, the domain model must support:

### Core Requirements
✅ **Partial**: frequency_hz, amplitude, phase_radians, track_id
✅ **SpectralFrame**: timestamp, partials, total_energy
✅ **Analysis**: immutable, queryable, cacheable
✅ **FrozenFrame**: editable snapshot with link to original
✅ **Transformation**: operation + parameters + target regions

### Must Add
⚠️ **Region**: frequency range, time range, boolean operations
✅ **TrackId**: link observations across frames within an analysis
⚠️ **Scale**: scale type with interval definitions
⚠️ **Temperament**: tuning system definition
⚠️ **FreezeState**: persistent snapshot for compositional building

### Should Add
⚠️ **HarmonicSeries**: named timbre (bell, clarinet, voice, etc.)
⚠️ **TrajectoryEdit**: vibrato, glissando, fade parameters
⚠️ **GenerativeAlgorithm**: parameterized generation rules
⚠️ **TransitionMethod**: morphing between states

### Analysis-Dependent
✅ **PartialTrack**: time-indexed observation trajectory (Phase 2 infrastructure)
⚠️ **FundamentalFrequency**: F0 detection (for harmonics, re-voicing)
⚠️ **HarmonicNumber**: calculated from frequency and F0

---

## Revised Architecture Philosophy

```
Audio File
    ↓
  Analysis (raw material)
    ↓
  Observations (frequency, amplitude, optional phase)
    ↓
  Tracked Partials (inferred identities and trajectories)
    ↓
  Musical Objects (Regions, FrozenFrames, collections)
    ↓
  Operations (Freeze, Transpose, Filter, etc.)
    ↓
  Transformations (composition state)
    ↓
  Output (render transformed spectrum)
```

NOT:

```
Audio File
    ↓
  FFT
    ↓
  Peak Detection
    ↓
  Tracking
    ↓
  Everything Else
```

---

## Questions for Validation

1. **Which operations are most essential for Phase 2?**
   - Spectral Freeze + Transposition + Filtering seem like MVP

2. **Are there other operations we're missing?**
   - Harmonic subtraction? Frequency-dependent filtering?
   - Partial group operations (keep only odd, only even)?

3. **Should frozen frames be versioned?**
   - Each edit creates new version?
   - Or linear history?

4. **How should rendering work?**
   - Render frozen frame back to audio?
   - Render sequence of frozen frames?
   - Export as audio or SPEAR format?

---

Generated: January 2026
SPIVAC Musical Operations: Compositional Capabilities
