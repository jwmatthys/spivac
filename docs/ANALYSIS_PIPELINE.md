# Analysis Pipeline Architecture

> **Design status:** This is an earlier pipeline exploration, not a Phase 2
> implementation specification. The current decisions and schedule are in
> [Phase 2 architecture revision](PHASE2_ARCHITECTURE_REVISION.md). In
> particular, use rustfft, Hungarian tracking, and no confidence scoring in
> Phase 2; aubio and advanced refinement are deferred.

## Overview

The **analysis pipeline** is a separate, replaceable system that **populates** the domain model. It transforms raw audio into structured `Analysis` objects that can be manipulated compositionally.

The pipeline is designed to be:
- **Modular** - Each stage is independent
- **Pluggable** - Analysis engines are swappable
- **Progressive** - Can start simple, improve over time
- **Transparent** - User controls analysis parameters
- **Debuggable** - Each stage produces viewable intermediate results

---

## Pipeline Stages

```
┌─────────────────────────────────────────────────────────────────┐
│                       AudioSource                               │
│  (Audio file / imported analysis / live input)                 │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                       Stage 1: Windowing                         │
│  Convert audio to overlapping frames with window function      │
│  Input: PCM audio                                               │
│  Output: WindowedFrame[]                                        │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                   Stage 2: FFT Analysis                          │
│  Transform each frame to frequency domain                       │
│  Input: WindowedFrame[]                                         │
│  Output: ComplexSpectrum[]  (magnitude + phase)                │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                    Stage 3: Peak Picking                         │
│  Identify local maxima (potential partials)                     │
│  Input: ComplexSpectrum[]                                       │
│  Output: PeakCandidate[]  (frequency, magnitude, phase)        │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                 Stage 4: Partial Tracking                        │
│  Connect peaks across frames into partials                      │
│  Input: PeakCandidate[]                                         │
│  Output: PartialTrack[]  (linked across time)                  │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│               Stage 5: Confidence Scoring                        │
│  Assess reliability of each partial detection                   │
│  Input: PartialTrack[]                                          │
│  Output: Partial[]  (frequency, amplitude, phase, confidence)  │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                   Stage 6: Normalization                         │
│  Normalize amplitudes and handle edge cases                     │
│  Input: Partial[]                                               │
│  Output: SpectralFrame[]  (ready for domain model)             │
└────────────────────────┬────────────────────────────────────────┘
                         │
                         ↓
┌─────────────────────────────────────────────────────────────────┐
│                     Domain Model                                 │
│  Analysis {                                                      │
│    frames: SpectralFrame[],                                     │
│    parameters: AnalysisParameters,                              │
│    metadata: AnalysisMetadata,                                  │
│  }                                                               │
└─────────────────────────────────────────────────────────────────┘
```

---

## Stage 1: Windowing

**Purpose**: Convert raw PCM audio into overlapping frames with spectral window applied.

```rust
pub struct WindowingParams {
    pub fft_size: usize,              // 1024, 2048, 4096, etc.
    pub hop_size: usize,              // Typically fft_size / 4
    pub window_type: WindowType,
}

pub enum WindowType {
    Hann,
    Hamming,
    Blackman,
    Kaiser { beta: f32 },
}

pub struct WindowedFrame {
    pub frame_index: usize,
    pub timestamp_seconds: f32,
    pub sample_index: usize,
    pub samples: Vec<f32>,            // Window-multiplied
    pub window_sum: f32,              // For magnitude correction
}

pub fn apply_window(
    audio: &[f32],
    sample_rate: u32,
    params: &WindowingParams,
) -> Vec<WindowedFrame> {
    // Create overlapping frames with window function
}
```

**Why This Stage**:
- Windowing reduces spectral leakage (sharp frequency boundaries)
- Overlap enables smooth frame transitions
- Hop size determines time resolution

**Parameters User Controls**:
- FFT size (frequency resolution vs. time resolution tradeoff)
- Hop size (how often to analyze)
- Window type (spectral shape preferences)

---

## Stage 2: FFT Analysis

**Purpose**: Transform windowed frames to frequency domain.

```rust
pub struct ComplexSpectrum {
    pub frame_index: usize,
    pub magnitude: Vec<f32>,          // Per FFT bin
    pub phase: Vec<f32>,              // Per FFT bin
}

pub fn compute_fft(
    windowed_frames: &[WindowedFrame],
    fft_size: usize,
) -> Vec<ComplexSpectrum> {
    // Use FFTW, rustfft, or other library
    // Output magnitude and phase for each bin
}
```

**Why This Stage**:
- FFT is the foundation of spectral analysis
- Magnitude tells us "how much" of each frequency
- Phase tells us "when" (useful for synthesis and morphing)

**Analysis Engine Options**:
1. **rustfft** (pure Rust, good for learning)
2. **FFTW** (fastest, via fftw-sys)
3. **aubio** (includes peak picking, via aubio-sys)
4. **librosa** (Python, for prototyping)

---

## Stage 3: Peak Picking

**Purpose**: Find frequency peaks (candidate partials) in the spectrum.

```rust
pub struct PeakCandidate {
    pub frame_index: usize,
    pub frequency_hz: f32,            // Interpolated
    pub magnitude: f32,               // Linear amplitude (0-1)
    pub magnitude_db: f32,            // dB scale
    pub phase_radians: f32,
    pub bin_index: usize,             // FFT bin this came from
}

pub struct PeakPickingParams {
    pub min_frequency: f32,           // E.g., 20 Hz
    pub max_frequency: f32,           // E.g., 20 kHz
    pub magnitude_threshold: f32,     // -60 dB
    pub prominence_ratio: f32,        // Peak must be X dB above neighbors
}

pub fn pick_peaks(
    spectra: &[ComplexSpectrum],
    sample_rate: u32,
    params: &PeakPickingParams,
) -> Vec<Vec<PeakCandidate>> {
    // For each frame:
    //   1. Find local maxima in magnitude spectrum
    //   2. Interpolate frequency (not just bin center)
    //   3. Filter by threshold and prominence
    //   4. Return sorted by magnitude (descending)
}
```

**Why This Stage**:
- Reduces data dimensionality (10,000 FFT bins → 10-100 peaks)
- Peaks represent physically plausible partials
- Magnitude sorting allows user to limit to "most important" partials

**Key Detail - Frequency Interpolation**:
```rust
// Parabolic interpolation for more accurate frequency estimate
// Don't just use bin center, interpolate within 3-bin window
pub fn interpolate_peak_frequency(
    magnitude: &[f32],
    bin_index: usize,
    sample_rate: u32,
    fft_size: usize,
) -> f32 {
    // Uses neighboring bin magnitudes to find true peak frequency
}
```

**User Controls**:
- Minimum/maximum frequency range
- Magnitude threshold (in dB)
- Peak prominence (how much higher than neighbors)
- Number of peaks to keep per frame

---

## Stage 4: Partial Tracking

**Purpose**: Link peaks across frames into continuous "partials" (sinusoids).

```rust
pub struct PartialTrack {
    pub track_id: TrackId,
    pub peaks: Vec<PeakCandidate>,   // Peaks across frames for this partial
}

pub struct PartialTrackingParams {
    pub max_frequency_deviation: f32,     // Hz, how much can freq change between frames
    pub max_amplitude_deviation: f32,     // Linear ratio, how much can amp change
    pub max_time_gap: usize,              // Frames, longest silence before splitting track
}

pub fn track_partials(
    peaks_per_frame: Vec<Vec<PeakCandidate>>,
    params: &PartialTrackingParams,
) -> Vec<PartialTrack> {
    // Connect peaks across frames
    // Handle:
    // - Birth: new partial starts
    // - Death: partial ends
    // - Continuation: frequency/amplitude change smoothly
    // One-to-one assignments; splits and merges need separate representation.
}
```

**Why This Stage**:
- Enables temporal operations (fade in/out, vibrato, time-stretch)
- Provides inferred continuity that can inform musical grouping
- Enables partial-specific edits

**Algorithm Notes**:
- Use Hungarian assignment in Phase 2, with gates and explicit unmatched cases.
- Assignment minimizes the chosen cost; it does not guarantee true identity.
- Handle births, deaths and bounded gaps explicitly; do not infer split/merge
  semantics from one-to-one assignment.
- See the [tracking contract](PHASE2_ARCHITECTURE_REVISION.md#tracking-contract)
  for identity and validation requirements.

**User Controls**:
- Frequency deviation tolerance
- Amplitude deviation tolerance
- Maximum gap before splitting

---

## Stage 5: Confidence Scoring

**Deferred:** This section describes a possible future stage, not Phase 2.

**Purpose**: Assess reliability of each partial detection.

```rust
pub struct ConfidenceMetrics {
    pub spectral_clarity: f32,        // Peak prominence relative to neighbors
    pub tracking_consistency: f32,    // How smoothly frequency changes
    pub magnitude_stability: f32,     // How stable amplitude is
    pub signal_to_noise: f32,         // Energy in peak vs. background
    pub overall_confidence: f32,      // Combined score (0-1)
}

pub fn score_confidence(
    partial: &PartialTrack,
    spectrum: &ComplexSpectrum,
    all_peaks: &[PeakCandidate],
) -> ConfidenceMetrics {
    // Compute multiple metrics
    // Combine into single confidence score
    
    // High confidence: sharp peak, stable frequency, good SNR
    // Low confidence: broad peak, wobbly frequency, background noise
}
```

**Why This Stage**:
- Not all peaks are equally reliable
- User can filter low-confidence partials
- Guides automatic editing decisions
- Enables A/B testing (with/without low-confidence partials)

**Confidence Signals**:
- **Spectral Clarity**: How much higher is the peak than neighbors?
- **Tracking Consistency**: Does frequency change smoothly over time?
- **Magnitude Stability**: Does amplitude stay reasonably constant?
- **Signal-to-Noise**: Is energy concentrated at the peak?

**User Controls**:
- Confidence threshold (filter out partials below X%)
- Weight individual metrics differently

---

## Stage 6: Normalization

**Purpose**: Convert tracking results into canonical domain model structures.

```rust
pub struct SpectralFrameRaw {
    pub frame_index: usize,
    pub timestamp_seconds: f32,
    pub sample_index: usize,
    pub peaks: Vec<PeakCandidate>,
}

pub fn normalize_to_analysis(
    tracks: &[PartialTrack],
    peaks_per_frame: &[Vec<PeakCandidate>],
    parameters: &AnalysisParameters,
    source_id: SourceId,
) -> Analysis {
    Analysis {
        id: AnalysisId::new(),
        source_id,
        parameters: parameters.clone(),
        frames: (0..num_frames).map(|frame_idx| {
            let peaks = &peaks_per_frame[frame_idx];
            
            SpectralFrame {
                frame_index: frame_idx,
                timestamp_seconds: frame_idx as f32 * hop_size as f32 / sample_rate as f32,
                sample_index: frame_idx * hop_size,
                partials: peaks.into_iter().map(|peak| {
                    Partial {
                        partial_id: PartialId::new(),
                        analysis_id: analysis_id,
                        frequency_hz: peak.frequency_hz,
                        amplitude: peak.magnitude,
                        phase_radians: Some(peak.phase_radians),
                        confidence: score_confidence(&peak, ...),
                        track_id: find_track(&peak, &tracks),
                        vibrato: None,     // Could detect here
                        onset_time: None,  // Could detect here
                        decay_rate: None,  // Could detect here
                    }
                }).collect(),
                total_energy: peaks.iter().map(|p| p.magnitude).sum(),
            }
        }).collect(),
        metadata: AnalysisMetadata {
            algorithm: "FFT-based peak picking".to_string(),
            algorithm_version: "1.0".to_string(),
            analysis_date: DateTime::now(),
            total_duration: (num_frames as f32 * hop_size as f32) / sample_rate as f32,
            num_frames,
        },
    }
}
```

**Why This Stage**:
- Bridges gap between audio processing and domain model
- Handles edge cases and defaults
- Computes metadata (duration, num frames, etc.)
- Assigns unique IDs

---

## Pluggable Analysis Engines

The pipeline is designed to support multiple analysis backends:

### Option 1: Simple Peak Picking (Phase 2)

```rust
pub struct SimplePeakPicker {
    params: PeakPickingParams,
}

impl SimplePeakPicker {
    pub fn analyze(&self, audio: &[f32], sample_rate: u32) -> Analysis {
        // 1. FFT
        // 2. Find peaks
        // 3. Simple frequency-based tracking
        // 4. Return Analysis
    }
}
```

**Pros**: Easy to understand and debug
**Cons**: Lower quality tracking, no vibrato/onset detection

### Option 2: aubio (Phase 3)

```rust
pub struct AubioAnalyzer {
    params: AubioParams,
}

// Use aubio-sys bindings to call libraubio
// Mature, production-tested algorithm
```

**Pros**: Better tracking, vibrato detection, onsets
**Cons**: FFI complexity, C dependency

### Option 3: Custom Spectral Tracking (Future)

```rust
pub struct SpectralTracker {
    // Implement sophisticated phase vocoder style tracking
    // Handle partial birth/death
    // Detect vibratos
}
```

**Pros**: Full control, optimized for music
**Cons**: Complex to implement correctly

### Option 4: Machine Learning (Speculative)

```rust
pub struct MLAnalyzer {
    model: TorchModel,  // Trained partial detector
}
```

**Pros**: Potentially better accuracy
**Cons**: Requires training data, computational cost

---

## Import from Legacy Formats

For Phase 1 compatibility, support importing existing analyses:

```rust
pub fn import_spear_format(path: &Path, source_id: SourceId) -> Result<Analysis> {
    // Parse Sigmund/SPEAR .txt file
    // Convert to Analysis domain model
    // Assign source_id reference
}

pub fn import_spivac_format(path: &Path, source_id: SourceId) -> Result<Analysis> {
    // Parse SpIVAC export format
}

pub fn import_pd_format(path: &Path, source_id: SourceId) -> Result<Analysis> {
    // Parse Pure Data pd-spivac format
}
```

**Key Point**: Imported analyses are stored in the same `Analysis` structure as computed analyses. User doesn't need to know the difference.

---

## User Interaction with Pipeline

### UI Flow

```
1. User loads audio file
   → Creates AudioSource

2. User clicks "Analyze"
   → Chooses analysis engine and parameters
   → Pipeline runs with progress bar
   → Creates Analysis object
   → Displays in main view

3. User reviews analysis
   → Can adjust confidence threshold
   → Can toggle individual partials on/off
   → Can re-analyze with different parameters

4. User applies transformations
   → Operates on Analysis (doesn't re-run pipeline)
   → Rendering shows transformed data
```

### Analysis Parameter UI

```
┌─────────────────────────────────────────────┐
│          Analysis Parameters                 │
├─────────────────────────────────────────────┤
│                                              │
│ FFT Size:        [2048______]  2048 bins    │
│ Hop Size:        [512_______]  25% overlap  │
│ Window:          [Hann  ▼]                  │
│                                              │
│ Frequency Range: [20_Hz] to [20000__Hz]    │
│ Mag Threshold:   [-60_dB_______]            │
│ Peak Prominence: [10_dB_______]             │
│                                              │
│ Tracking:        [Simple ▼]                 │
│   Max Freq Dev:  [100_Hz_______]            │
│   Max Amp Dev:   [0.5_ratio____]            │
│                                              │
│ Confidence:      [70%________] threshold    │
│                                              │
│ [Cancel]  [Preview]  [Analyze]              │
│                                              │
└─────────────────────────────────────────────┘
```

---

## Pipeline Validation

Each stage can produce intermediate results for debugging:

```rust
pub struct PipelineDebugOutput {
    pub windowed_frames: Option<Vec<WindowedFrame>>,
    pub spectra: Option<Vec<ComplexSpectrum>>,
    pub peaks_per_frame: Option<Vec<Vec<PeakCandidate>>>,
    pub tracks: Option<Vec<PartialTrack>>,
    pub confidence_scores: Option<Vec<Vec<ConfidenceMetrics>>>,
}

pub fn analyze_with_debug(
    audio: &[f32],
    sample_rate: u32,
    params: &AnalysisParameters,
) -> (Analysis, PipelineDebugOutput) {
    // Run pipeline, capture intermediate results
}
```

**Debug Visualizations**:
- Raw waveform
- FFT magnitude spectrum
- Detected peaks overlaid on spectrum
- Partial tracks over time
- Confidence scores per partial

---

## Performance Considerations

### Processing Time

```
FFT (1M samples, 2048 FFT): ~50ms
Peak Picking: ~20ms
Partial Tracking: ~100ms
Confidence Scoring: ~50ms
─────────────────────────────
Total: ~220ms (5-10s audio)
```

### Optimization Strategies

1. **Incremental Analysis**
   - Analyze only new audio (live stream)
   - Cache intermediate stages

2. **Multi-threading**
   - Frame-parallel FFT
   - Per-frame peak picking

3. **GPU Acceleration** (future)
   - FFT on GPU
   - Spectrum processing

---

## Pipeline Evolution

### Phase 2: Minimal Viable Pipeline
- Simple windowing + rustfft
- Basic peak picking
- Hungarian tracking and time-indexed trajectories
- No confidence scoring

### Later: Optional Enhancements
- Multiple window types
- Consider aubio integration if user testing warrants it
- Vibrato/onset detection

### Phase 4+: Advanced Features
- Real-time processing
- GPU acceleration
- Machine learning detection
- Spectral morphing analysis

---

Generated: January 2026
SPIVAC Analysis Pipeline Architecture
