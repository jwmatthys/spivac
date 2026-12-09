# Core implementation status

## Status: Foundation, Phase 2 Milestones 1–4, Phase 3 Milestones 5–8, and Phase 4 Milestones 9–12 complete

The persisted-session core supports saved analyses, transformation
evaluation, non-destructive workspace history and branch round trips. The
foundation platform gate passed native Apple Silicon core, source-link, strict
Clippy and Tauri DMG validation. Phase 2 Milestone 1 adds WAV loading and raw
FFT analysis-frame generation; Milestone 2 adds deterministic frame-local
spectral peak detection; Milestone 3 adds deterministic Hungarian partial
tracking; Milestone 4 converts those results to the existing persisted
analysis model. Phase 3 Milestone 5 adds track-based captured selections and
observation-level track freezes using that persisted data. Phase 3 Milestone 6
adds live frequency-range and amplitude-threshold observation filters through
the existing graph selection and evaluation model. Phase 3 Milestone 7 adds
selection-aware additive, multiplicative, exponential, and inversion frequency
transforms through the existing graph and evaluation model. Phase 3 Milestone 8
adds tolerance-limited quantization to six built-in scales using logarithmic
pitch distance. Phase 4 Milestone 9 adds explicit-fundamental harmonic
stretching and compression through the existing graph evaluator. Phase 4
Milestone 10 adds graph-based spectral-region extraction and materialization
as reusable persisted analyses. Phase 4 Milestone 11 adds deterministic
Hungarian track correspondence between distinct analyses, persisted as
session-level correspondence sets. Accepted foundation limitations remain
listed below. Phase 4 Milestone 12 summarizes two analyses and their persisted
track correspondence in a reusable `RegionMatch`.

## Implemented

| Module | Current implementation |
| --- | --- |
| `domain` | Typed IDs and serializable session, analysis, track correspondence, region match, selection, graph, revision, command, playback, built-in scale quantization, harmonic stretch and region extraction records. |
| `session` | Format 1.0 manifest validation, atomic ZIP save/load, immutable in-memory archive snapshots, duplicate JSON-key rejection, lazy chunk SHA-256 verification, multi-chunk round trips, persisted correspondence sets and region matches, linked-source status and identity-checked relinking. URI handling currently supports a conservative subset of format-valid links. |
| `analysis` | On-demand verified JSONL chunks; frame, observation and track lookup; track and track-set selections; observation-backed track freezes; explicit full-analysis integrity verification. |
| `analysis_engine` | Mono/stereo WAV loading and normalization, reusable `rustfft` plans, periodic-Hann windowing, deterministic raw-spectrum frame generation, configurable frame-local peak detection, Hungarian tracking and conversion to persisted analysis objects. |
| `ui` | Tauri desktop can analyze a WAV into a temporary unsaved workspace, save it as a `.spivac` session, open existing sessions, and expose their evaluated materials to the frontend. Whole-material and region transforms support temporal and static materials, including editable frequency pivots. Extracted frames persist as zero-duration graph-backed materials. Offline additive audition plays materials and transient freezes through Web Audio. Non-persistent Harmonic Exposure ranks tracked partials independently per frame and defaults to at most 16 simultaneously; untracked temporal observations are excluded. Static frames retain observation ranking. Imported audio remains linked to its original file. |
| `graph` | DAG, topological order, node and selection-reference validation, cycle detection, parameter validation, two-analysis correspondence nodes and three-input region-match nodes. |
| `workspace` | Atomic workspace transactions, undo/redo and immutable-object checks. Branch checkout is represented by a validated workspace transition. |
| `evaluation` | Source, freeze, gain, filter, scale quantize, harmonic stretch, region extraction/materialization, track correspondence, region matching, transpose, set-frequency and set-amplitude evaluation; frequency-range and amplitude-threshold filters; scoped temporal frames; captured and live selections; shareable disposable result cache. |
| `tests/core_integration.rs` | Save/load and evaluation without source audio, branch checkout, undo/redo, comparison slots and shared cache reuse. |

Analysis tracks are inferred continuity, not voices or instruments. Peak
detection reports independent frame-local observations; tracking links them
without assigning musical meaning. Persisted tracks are represented by
`Analysis.track_ids` and observation `track_id` references, not separate track
records. Additional analysis formats remain unimplemented. Browser-only
frontend preview does not have access to local files or the Tauri session bridge.

## Evaluation and caching

`Evaluator::evaluate_frames` decodes overlapping chunks for frame-local
operations. Session open reads the entire archive into memory; each analysis
store hashes those immutable bytes once on its first evaluation request.
Freeze requests its resolved frame and neighbors, extending the
search across equal timestamps. Captured selections first resolve against
the requested input; missing members are searched incrementally in upstream
chunks rather than materializing the complete timeline. A missing member can
still require reading every chunk. A whole-view request intentionally returns
the entire materialized view. Scoped reads validate the chunks they touch;
cross-chunk ordering and analysis-wide observation uniqueness require
`AnalysisStore::verify_all()`.

`EvaluationCache` can be shared by evaluators using `with_cache`. Keys include
the evaluator version, exact scope, ordered node path, referenced selection
definitions, analysis metadata, source provenance and the SHA-256 of the
captured archive bytes.
Key equality compares the
complete encoded key, not just a hash. New dependencies use new keys;
old branch and undo results remain reusable until eviction. Results are
published only after successful evaluation; cache misses and eviction never
start analysis. The LRU has a configurable **estimated** byte budget
(64 MiB by default); its estimates are not a process-wide memory limit.
Caller-held views remain alive after eviction.

## Verification

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
cargo clippy --manifest-path src-tauri/Cargo.toml --no-default-features --all-targets -- -D warnings
```

Previously verified on Linux: **135 tests passed**, with three manual
measurements ignored by default. The 100,000-frame measurement was rerun and
passed with snapshots; the 10,000-frame result below is from the earlier
implementation. Strict core-only Clippy passed. The source-instrumented
results and numeric comparison policy are in [COVERAGE_REPORT.md](COVERAGE_REPORT.md).

**Verified locally on native Windows (2026-12-07):** Windows 11 Home
10.0.26300 (build 26300), x64 / `x86_64-pc-windows-msvc`; rustc and Cargo
1.99.0, Node 24.20.0, npm 12.2.3. The requested core test command passed:
136 passed, 3 ignored, 0 failed (139 discovered, including the 0-test
doc-test target). The separately requested `source_links` command passed all
12 tests, including Windows-only path-rejection tests. Strict no-default-
features all-target Clippy passed with `-D warnings`.

`npm ci` succeeded. The exact `npm run build -- --target
x86_64-pc-windows-msvc` invocation was rejected by npm 12 with
`EUNKNOWNCONFIG` before the script ran. The direct equivalent
`npx tauri build --target x86_64-pc-windows-msvc` succeeded and generated:
`src-tauri/target/x86_64-pc-windows-msvc/release/bundle/msi/spivac_0.1.0_x64_en-US.msi`
(4,022,272 bytes) and
`src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/spivac_0.1.0_x64-setup.exe`
(2,701,138 bytes). The full app build emitted three Rust warnings; the
requested strict no-default-features Clippy command emitted none.

**Verified locally on native Apple Silicon macOS (2026-12-07):** macOS
27.2.1, arm64 / `aarch64-apple-darwin`; rustc 1.99.0
(`b940084d7`, 2026-09-28), Cargo 1.99.0 (`5f94df478`, 2026-08-27),
Node 24.21.0, npm 12.2.1; installed Rust target
`aarch64-apple-darwin`.
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
passed with 135 passed, 3 ignored, 0 failed (138 discovered, including the
0-test doc-test target). The separately requested `source_links` command
passed all 11 tests. Strict no-default-features all-target Clippy passed
with `-D warnings`. The first invocation reported that `cargo-clippy` was
missing; after `rustup component add clippy`, rerunning the exact command
passed.

The Windows baseline is 136 passed, 3 ignored. The one-test difference is
platform-conditional, not a missing macOS test: macOS runs the single
`#[cfg(unix)] percent_encoded_colon_addresses_posix_filename` test, while
Windows runs `windows_rejects_colon_and_backslash_in_relative_path_segments`
and `windows_rejects_non_native_and_ambiguous_absolute_paths` in its place.
The other source-link tests, including URI separator rejection and relinking,
passed on macOS.

`npm ci` succeeded. `npm run build -- --target aarch64-apple-darwin`
succeeded without a fallback command and generated
`src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/spivac_0.1.0_aarch64.dmg`
(3,906,502 bytes; 3.73 MiB). `hdiutil verify` reported a valid image. The
mounted `spivac.app/Contents/MacOS/spivac` and the release executable both
identified as Mach-O 64-bit arm64. `npm ci` reported two dependency audit
advisories (one moderate, one high); install-script warnings noted blocked
esbuild and fsevents scripts. The app build emitted the existing bundle
identifier warning (`com.spivac.app` ends in `.app`) and three Rust warnings.

The numerical golden test passed on Linux, Windows and macOS for committed
baseline `b107103`. The core-test steps for commit `f981344` passed on Linux,
Windows and macOS in [CI run 47629843002](https://github.com/jwmatthys/spivac/actions/runs/47629843002).
Those historical results do not verify the current revision's expanded URI,
snapshot and cache-identity changes on macOS. The format audit and its
remaining gaps are in [FORMAT_CONFORMANCE_REPORT.md](FORMAT_CONFORMANCE_REPORT.md).

The reader limits the manifest and each uncompressed analysis chunk to
64 MiB, archives to 100,000 entries, and compressed in-memory snapshots to
512 MiB. Snapshot reads reject a known over-limit size before allocation and
cap reads if the file grows after metadata inspection. Save rejects an asset
that exceeds its declared size before writing it completely. These are
implementation limits, not format limits: larger otherwise-valid projects
are rejected explicitly.

## Performance observation

The release-mode synthetic 100,000-frame fixture passed with snapshots:
save 4.26 s, open 6.91 ms, first frame 33.57 ms, subsequent freeze 6.34 ms,
and 40 repeated graph evaluations 14.94 ms. Peak test-process RSS was
180,384 KiB, including fixture creation. These are single Linux measurements, not
steady-state memory or performance guarantees. Workload, cache statistics,
limitations and reproduction steps are in
[CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md).

## Phase 2 — Milestone 1: WAV loading and frame generation

**Status: implemented and verified on native Apple Silicon macOS.** The
platform-independent `analysis_engine` API uses `hound` for WAV decoding and
`rustfft` for forward transforms. It accepts mono and stereo WAV files with
16-, 24- or 32-bit integer PCM and 32-bit IEEE float, preserves positive sample
rates, and downmixes stereo by averaging channels. Integer PCM is scaled by
`2^(bits_per_sample - 1)`; finite float samples are preserved without clipping.

`AnalysisParameters` defaults to an FFT size of 2048, hop size of 512 and a
periodic Hann window, `w[n] = 0.5 * (1 - cos(2*pi*n/N))`. Frames use complete
windows only: for `M` samples, FFT size `N` and hop `H`, frame count is zero
when `M < N`, otherwise `1 + floor((M - N) / H)`. Frame `i` starts at sample
offset `i * H`; timestamp is `sample_offset / sample_rate`. Each frame stores
the unnormalized complex bins from DC through Nyquist (`N/2 + 1` bins), along
with its index, offset, timestamp, FFT/hop sizes and sample rate. The reusable
engine retains its rustfft planner and work buffer. Frame generation does not
perform peak extraction or tracking; see Milestone 2 for the independent
peak-detection step.

The desktop Open Audio workflow uses a 4096-sample FFT and 512-sample hop.
For shorter files, it uses the largest power-of-two FFT that fits the audio,
with the hop capped at the FFT size. Existing saved analyses are unchanged.
Future work: add an options window where users can choose the FFT size for
new analyses.

`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
passed: **146 passed, 3 ignored, 0 failed**. This includes 10 WAV/frame
integration tests and the periodic-Hann unit test. Strict all-target
no-default-features Clippy passed with `-D warnings`; rustfmt checks passed.

The repeatable `analysis_frames` benchmark creates deterministic mono 16-bit,
48 kHz, 440 Hz WAV files; the measured load interval covers WAV decode, and the
analysis interval covers frame generation using the default parameters. Each
measurement below is a single direct executable run after compilation. The
retained-data estimate sums decoded sample capacity, frame-vector capacity and
spectral-bin capacities. Peak RSS is from `/usr/bin/time -l`; it includes
process/runtime and temporary-file overhead, but excludes Cargo compilation.
These are local observations, not performance guarantees.

| WAV duration | Frames | Load (ms) | Frame generation (ms) | Retained data (bytes) | Peak RSS (bytes) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 10 s | 934 | 4.327 | 6.864 | 9,646,048 | 18,087,936 |
| 60 s | 5,622 | 14.894 | 22.843 | 58,025,184 | 79,413,248 |
| 5 min | 28,122 | 68.179 | 128.475 | 290,225,184 | 373,833,728 |

Build the benchmark with
`cargo bench --manifest-path src-tauri/Cargo.toml --bench analysis_frames --no-run`,
then run the reported executable under `/usr/bin/time -l` with `10`, `60` or
`300` as its sole argument to reproduce a case. The benchmark build completed;
it also reported three warnings in existing legacy `analysis`, `io` and
`transform` modules. The strict no-default-features Clippy command above
reported no warnings.

## Phase 2 — Milestone 2: Deterministic peak detection

**Status: implemented and verified on Linux.** `detect_peaks` accepts one
`AnalysisFrame` and `PeakDetectionParameters`; it has no state shared between
frames. It returns `DetectedPeak` values in ascending bin order, with bin
index, bin-center frequency, raw FFT magnitude and complex-bin phase. Detection
uses strict local maxima in magnitude, requiring magnitude to be strictly
greater than `min_magnitude`. DC and the final spectrum bin are tested against
their single available neighbor. Frequency bounds are inclusive. No
interpolation, masking, tracking, trajectory construction or musical inference
is applied. Threshold selection must account for the unnormalized FFT scale
and any sidelobes from the analysis window.

Defaults are `min_magnitude = 1.0`, `min_frequency_hz = 20.0` and
`max_frequency_hz = 20,000.0`. Invalid thresholds, frequency ranges, sample
rates, FFT sizes, bin counts and non-finite spectrum values return explicit
errors.

Integration tests cover a single sine, two tones, closely spaced tones,
silence, deterministic low-level noise, DC, Nyquist, deterministic repeated
output, threshold and frequency bounds, malformed frame input, and the full
WAV → frames → peaks pipeline.
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
--test analysis_engine` passed **17 tests**.
The full no-default-features suite passed **153 tests**, with 3 ignored;
strict all-target Clippy and formatting checks for the changed Rust files
passed.

The `analysis_frames` release benchmark now measures frame generation and
per-frame peak detection separately. These single-run Linux measurements use
deterministic mono 16-bit, 48 kHz, 440 Hz WAV files, default frame parameters
and a detection threshold of 150 raw FFT magnitude units. Each frame produced
one peak (minimum, mean and maximum counts shown); these are local observations,
not performance guarantees.

| WAV duration | Frames | Frame generation (ms) | Peak detection (ms) | Total peaks | Peaks/frame min / mean / max |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 10 s | 934 | 8.074 | 5.883 | 934 | 1 / 1.000 / 1 |
| 60 s | 5,622 | 48.017 | 36.358 | 5,622 | 1 / 1.000 / 1 |
| 5 min | 28,122 | 248.013 | 225.209 | 28,122 | 1 / 1.000 / 1 |

Reproduce a duration with
`cargo bench --manifest-path src-tauri/Cargo.toml --no-default-features
--bench analysis_frames -- 10`, replacing `10` with `60` or `300`.

## Phase 2 — Milestone 3: Hungarian partial tracking

**Status: implemented and verified on Linux.** `track_peaks` takes the ordered
analysis frames and the detected peaks for each frame. It builds an
augmented assignment matrix with dummy rows and columns, then solves the
minimum-cost one-to-one assignment with a pure-Rust Hungarian algorithm.
Assignment cost is absolute frequency distance in Hz; the configurable
`max_frequency_deviation_hz` gate defaults to **50 Hz**. Magnitude is retained
in observations but is not part of the initial cost.

Unmatched peaks start tracks with deterministic `TrackId`s. Unmatched tracks
end immediately. Empty frames and gaps in frame indices end all active tracks;
there is no gap filling, resurrection, interpolation, smoothing or assignment
across a gap. Each track stores start/end frame indices and ordered
observations containing frame index, timestamp, frequency and magnitude.
IDs are deterministic within a result, not identities across reanalysis.
Crossing and ambiguous peaks can still produce identity errors; tracks are
analysis hypotheses, not voices, notes, instruments or musical objects.

The 9 tracking integration tests cover a stable sine, two tones, crossing
peaks, appearance/disappearance, silence, a frequency gate, skipped frames,
determinism/reproducibility, one-to-one matching and a case where Hungarian
assignment improves on greedy pairing. The full no-default-features suite
passed **162 tests**, with 3 ignored; strict all-target Clippy and formatting
checks passed.

The release benchmark measures frame generation, peak detection and tracking
separately. These single-run Linux measurements use deterministic mono 16-bit,
48 kHz, 440 Hz WAV files, default frame parameters, a 150-unit peak threshold
and the 50 Hz tracking gate. Each input frame has one detected peak.

| WAV duration | Frames | Frame generation (ms) | Peak detection (ms) | Tracking (ms) | Tracks | Assignments |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 s | 934 | 8.050 | 6.094 | 0.236 | 1 | 933 |
| 60 s | 5,622 | 47.180 | 38.722 | 1.546 | 1 | 5,621 |
| 5 min | 28,122 | 251.492 | 187.081 | 7.232 | 1 | 28,121 |

These are local observations, not performance guarantees. Reproduce each run
with the benchmark command above, changing the duration argument to `10`,
`60` or `300`.

## Phase 2 — Milestone 4: Analysis object generation

**Status: implemented and verified on Linux.** The conversion-only
`convert_to_persistable_analysis` API maps engine frames, detected peaks and
tracks into the existing domain `Analysis` metadata and JSONL frame chunk.
Observation IDs are deterministic (`obs_<frame>_<bin>`); tracker IDs are
preserved, observations are ordered by frequency and bin, and the chunk
descriptor records its byte length and SHA-256 digest. The persisted analysis
retains the frame reference, timing, FFT/window, peak-detection and tracking
parameters. Empty input produces zero frames and no chunk assets.

The converter validates frame, peak and track correspondence and performs no
detection, tracking or DSP. The existing persistence format has no separate
track records: tracks are reconstructed from the analysis track-ID list and
frame observation references. Zero-frequency peaks are explicitly rejected
because the persisted observation model requires positive frequencies; they
are not silently discarded.

Integration tests cover a WAV sine end to end through conversion, save, load,
`AnalysisStore::verify_all`, track reconstruction and graph evaluation without
rerunning analysis; two-tone deterministic IDs and observation ordering; empty
analysis; and the zero-frequency schema boundary. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **166 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 3 — Milestone 5: Track selection and extraction

**Status: implemented and verified on Linux.** `AnalysisStore::select_track`
and `select_tracks` create captured track selections that existing graph
`Filter` operations consume to return the selected observation subset.
Multi-track inputs are deduplicated and ordered deterministically; empty
selections are valid, while unknown track IDs return an explicit error.

`AnalysisStore::freeze_track` snapshots a track as captured observation
references scoped to the source analysis. Unlike a track selector, the frozen
selection does not include observations later added to that track and remains
available after save/load. These operations preserve track provenance without
assigning musical meaning or adding new DSP or tracking behavior.

Integration tests cover track lookup, missing IDs, empty and overlapping
multi-track selections, graph filtering, frozen membership after additional
observations appear, and session save/load. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **169 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 3 — Milestone 6: Partial filtering

**Status: implemented and verified on Linux.** `FrequencyRange` live
observation selections retain frequencies inclusively between the configured
minimum and maximum. The new `AmplitudeThreshold` rule retains observations
with amplitude greater than or equal to its validated, non-negative minimum.
Both rules use existing captured/live `Selection` records and `Filter` with
`KeepSelected`; they can be anchored after track or frozen-observation
selection nodes. No tracking, analysis, or musical interpretation is added.

Integration tests cover empty input, no and all matches, inclusive frequency
and amplitude boundaries, track selection followed by filtering, frozen
selection followed by filtering, invalid amplitude thresholds, and
save/load/evaluation of the persisted graph and rules. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **172 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 3 — Milestone 7: Frequency transformations

**Status: implemented and verified on Linux.** `FrequencyTransform` applies
additive, multiplicative (with or without a pivot), exponential, or invert formulas to observation
frequencies, optionally limited by an existing selection. All other
observation data, selection membership, and provenance remain unchanged.
Parameters must be finite; ratios, inversion pivots, and exponential
exponents must be strictly positive. Multiplicative and exponential pivots may
be zero. At zero, exponential uses the legacy frequency power formula; at a
positive pivot it uses logarithms to avoid overflow in the intermediate
frequency-to-pivot ratio. Exponent `1` preserves exact identity.
Non-finite or non-positive results are rejected.

Integration tests cover all modes, positive and negative additive shifts,
multiplicative octave changes and compression, exponential identity,
compression and expansion, an extreme frequency-to-pivot ratio, inversion
twice, invalid parameters and outputs, preservation of non-frequency fields,
selection/filter/frozen-selection chaining, graph evaluation, and save/load.
The full `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
suite passed **175 tests**, with 3 ignored. Strict all-target
no-default-features Clippy passed with `-D warnings`.

## Phase 3 — Milestone 8: Scale quantization

**Status: implemented and verified on Linux.** `QuantizeToScale` snaps
frequencies to the nearest octave-repeating degree in Chromatic 12-TET,
Chromatic 24-TET, Major, Natural Minor, Pentatonic Major, or Pentatonic Minor.
It compares logarithmic pitch distance in cents and only snaps within the
configured tolerance; otherwise, the frequency remains unchanged. Ties resolve
to the lower frequency. Root frequencies must be finite and positive, and
tolerances must be finite and non-negative. Existing selection scoping and
graph serialization are used, with all non-frequency observation fields
preserved.

Integration tests cover exact and near scale degrees, all six scales,
out-of-tolerance values, frozen-selection scoping, invalid parameters,
frequency-only changes, graph evaluation, and save/load. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **178 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 4 — Milestone 9: Harmonic stretching and compression

**Status: implemented and verified on Linux.** `HarmonicStretch` adjusts
observation frequencies relative to a supplied positive fundamental. A ratio
of `1` preserves the input exactly, ratios above `1` expand harmonic spacing,
and ratios between `0` and `1` compress it. The fundamental remains fixed.
The operation uses existing optional selection scoping; invalid parameters
and non-finite or non-positive results are rejected. No automatic harmonic
detection or classification is performed.

Integration tests cover identity, expansion, compression, fixed fundamental,
frozen-selection scoping, invalid parameters and results, preservation of
non-frequency fields, graph evaluation, and save/load. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **182 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 4 — Milestone 10: Spectral region extraction

**Status: implemented and verified on Linux.** `ExtractRegion` filters graph
frames and observations with inclusive time and frequency bounds.
`Evaluator::extract_region` materializes the evaluated node as a standalone
persistable analysis with local consecutive frame indices, preserved sample
indices and timestamps, and only the track references used by retained
observations. Empty output is valid. The returned analysis and assets can be
added to the session, saved, loaded, integrity-verified, and evaluated through
a new `Source` node without re-running analysis.

Integration tests cover frequency-only, time-only, combined, single-frame,
full-analysis, and empty extraction; retained tracks; save/load;
`verify_all()`; source-graph evaluation; downstream transformation; invalid
bounds; and preserved frame timing. The full
`cargo test --manifest-path src-tauri/Cargo.toml --no-default-features` suite
passed **188 tests**, with 3 ignored. Strict all-target no-default-features
Clippy passed with `-D warnings`.

## Phase 4 — Milestone 11: Track correspondence

**Status: implemented.** `CreateCorrespondence` evaluates two distinct
analysis-source graph inputs and emits a `CorrespondenceSet`. Per-track mean
frequency, frequency range, and duration determine admissible candidate costs;
mean-frequency and duration-ratio gates reject candidates before assignment.
The existing Hungarian solver assigns one-to-one matches while allowing either
side to remain unmatched. Confidence scores are descriptive normalized-cost
metadata only; they do not represent probability, identity, or musical meaning.
No analysis values are modified.

Correspondence sets persist in the session manifest with their input analysis
IDs, matched track IDs, confidence scores, and gate parameters. Session
validation checks analysis/track references, unique assignments, gate values,
and set-to-graph-operation consistency. Integration tests cover identical
analyses, deterministic one-to-one matches, unmatched tracks, frequency and
duration gate rejection, invalid references, graph evaluation, save/load, and
`verify_all()`. A focused assignment test confirms Hungarian matching beats
greedy pairing for a counterexample.

The full `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
suite passed **195 tests**, with 3 ignored. Strict all-target no-default-
features Clippy passed with `-D warnings`.

## Phase 4 — Milestone 12: Spectral region matching

**Status: implemented.** `CreateRegionMatch` consumes two analysis sources and
the graph node for a persisted `CorrespondenceSet`; it emits a persisted
`RegionMatch` without recomputing track relationships or modifying either
analysis. The result retains the exact track-pair references and records
matched/unmatched track counts, average paired-track mean-frequency
difference, average duration ratio, matched duration, and matched observation
count. Matched duration sums the shorter duration of each pair; observation
count includes matched-track observations from both analyses. With no matches,
averages are `null` and the duration and observation count are zero.

Empty or fully unmatched analyses are valid. Session validation checks the
region match against its graph operation, analyses, correspondence set, track
references, counts, and finite statistics. Integration tests cover identical
and partial matches, unmatched tracks on either side, empty analyses,
determinism, graph evaluation, save/load, `verify_all()`, and invalid
relationships. Spectral Morphing consumes the persisted `RegionMatch` without
recomputing track relationships.

The full `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
suite passed **199 tests**, with 3 ignored. Strict all-target
no-default-features Clippy passed with `-D warnings`.

## Phase 4 — Milestone 13: Spectral morphing

**Status: implemented.** `CreateSpectralMorph` consumes two analysis sources
and a persisted `RegionMatch`, validates that all three inputs refer to the
same ordered analyses, and materializes a new persistable `Analysis`. It uses
the recorded track pairs without recomputing correspondence and accepts only
finite `morph_amount` values in `[0, 1]`.

Matched tracks are aligned by normalized observation position and linearly
resampled to the larger input track length. Frequency, amplitude, and matched
timestamps are linearly interpolated. Unmatched tracks and untracked
observations fade by `1 - morph_amount` on the source side and
`morph_amount` on the target side. At either endpoint the result contains the
selected input's observations and frames; output observation and track IDs are
fresh. Intermediate phase values are unset. The output is stored as a normal
analysis with morph provenance in its parameters, so it can be saved, loaded,
verified with `verify_all()`, and used as a new graph source.

Integration tests cover endpoints, midpoint values, unequal track lengths,
matched and unmatched tracks, empty analyses and matches, deterministic
materialization, invalid parameters and inputs, persistence, integrity
verification, and evaluation from the persisted output.

## Future Features

These are roadmap items only; none is implemented:

- Spectral Envelope Morphing — **Not Implemented**
- Polynomial Frequency Mapping — **Not Implemented**
- Temperament Mapping — **Not Implemented**
- Harmonic Re-voicing — **Not Implemented**
- Modal Morphing — **Not Implemented**

The full `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`
suite passed **201 tests**, with 3 ignored. Strict all-target
no-default-features Clippy passed with `-D warnings`.

## Remaining work and risks

1. **Accepted limitation:** the 512 MiB snapshot cap is per archive, not a
   process-wide memory budget. Multiple snapshots, decoded chunks and
   caller-held views can collectively exceed available memory. Large archive
   files above the cap are deliberately rejected.
2. **Accepted source-access limitation:** the core documents caller
   authorization and hashes bytes from an open file handle during inspection
   or relink. It returns a path/status, not a durable verified handle; a
   consumer must reopen and verify the actual handle it reads. No UI or source
   consumer is included in this phase.
3. Session open does not verify unread chunk contents or cross-chunk
   invariants. Full integrity requires explicit `AnalysisStore::verify_all()`.
   ZIP64/encryption/BOM adversarial cases and aggregate hostile archive
   workloads remain outside the verified matrix.
4. The cache uses a linear LRU lookup and reserializes dependency paths on
   requests. It does not deduplicate concurrent in-flight jobs, cancel stale
   work, enforce worker backpressure or account for all allocations held by
   active callers. `AnalysisStore`'s public chunk cache is not independently
   budgeted. Large chunks, whole-view evaluation and long graph paths still
   need broader profiling and stronger memory controls.
5. The initial fingerprint costs O(archive size) once per `AnalysisStore`.
   A concurrent rewrite during capture is not synchronized into a
   transactional filesystem snapshot. External changes after capture are not
   detected until reload. SHA-256 is an integrity check, not authentication.
6. Expand multi-layer, live-selection and multi-platform integration tests.
   The documented numerical golden cases passed on all three platforms at
   the committed baseline, but broader cases and discrete boundary decisions
   need verification.
7. The synthetic scale tests use a single project head for their alternating
   branches and only frozen graph outputs. Larger distinct branch histories,
   long paths, full-timeline operations, concurrency and real-world audio
   data require additional testing.

## Recommended next milestone

**Foundation, Phase 2 Milestones 1–4, Phase 3 Milestones 5–8, and Phase 4 Milestones 9–11 are complete.**
This does not claim exhaustive session-format conformance; unread-chunk
integrity, aggregate memory use and post-check file replacement remain explicit
limitations. Current snapshots deliberately do not detect on-disk changes
until reload.

The completed analysis pipeline is:

1. WAV loading — complete
2. `rustfft` integration — complete
3. Analysis-frame generation — complete
4. Peak detection — complete
5. Hungarian tracking — complete
6. Conversion to persisted analysis objects — complete
7. Track selection and extraction — complete
8. Partial filtering — complete
9. Frequency transformations — complete
10. Scale quantization — complete
11. Harmonic stretching and compression — complete
12. Spectral region extraction — complete
13. Track correspondence — complete
14. Spectral region matching — complete

Tracks represent inferred continuity, not musical objects.
