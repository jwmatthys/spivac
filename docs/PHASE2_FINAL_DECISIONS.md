# SPIVAC Phase 2: Final Design Decisions

> **Partially superseded:** UI preferences remain useful, but the analysis
> backend, dependencies, and schedule below are historical. See the
> [current Phase 2 architecture](PHASE2_ARCHITECTURE_REVISION.md): rustfft and
> Hungarian tracking are required; aubio and confidence scoring are deferred.

Generated from user interview, January 2026

---

## Partial Visualization & Filtering

### Spectrogram Display
- **Format**: Heatmap (time × log-frequency)
- **Color Encoding**: Viridis perceptual color map (amplitude → brightness)
- **Frequency Axis**: Log scale (musical, perceptually uniform)
- **Time Axis**: Linear (seconds)

**Why log frequency**: 
- Humans perceive pitch logarithmically
- Equal spacing on screen = equal musical intervals
- 100-200 Hz gets same screen space as 1-2 kHz (more useful)

**Why viridis**:
- Perceptually uniform (brightness increases uniformly)
- Colorblind-friendly
- Clear distinction between weak and strong peaks

### Partial Filtering Controls
- **Control 1**: Frequency range slider (20 Hz - 20 kHz)
- **Control 2**: Top N partials spinner (1 - 100)

**Behavior**: Show top N partials that fall within frequency range

**UI Example**:
```
┌─────────────────────────────────────┐
│ Frequency Range:                    │
│ [20 Hz ━━━━━━━━ 5000 Hz]           │
│                                     │
│ Top N Partials:                     │
│ [15] partials (by amplitude)        │
│                                     │
│ [Update Spectrogram]                │
└─────────────────────────────────────┘
```

**Note**: Confidence scoring **not computed** (not useful for this project)

---

## Analysis Pipeline Configuration

### Processing Parameters
- **Input**: Complete audio files (offline only)
- **FFT Size**: 2048 bins (default, user-selectable)
- **Hop Size**: 512 samples (25% overlap)
- **Window Function**: Hann (default)
- **Sample Rate**: Auto-detect from file

### Peak Detection
- **Algorithm**: aubio (production-tested)
- **Magnitude Threshold**: -60 dB (default, user-adjustable)
- **Peak Prominence**: 10 dB above neighbors (default)
- **Confidence Scoring**: Disabled (not exposed in UI)

### Partial Tracking
- **Algorithm**: Hungarian algorithm (optimal assignment)
- **Max Frequency Deviation**: 100 Hz between frames
- **Max Amplitude Deviation**: 0.5 × current amplitude
- **Tracking ID**: Assigned but not shown in Phase 2 UI

---

## Test Audio Strategy

### Primary Test Case: Real Speech Sample
- **Purpose**: Validate robustness on complex, inharmonic content
- **Why**: Better demonstrates real-world capabilities than synthetic harmonics
- **Source**: Find or record real human speech (5-10 seconds)
- **Analysis Focus**: Can we handle F0 extraction + partial detection on real voice?

### Why Not Synthetic Harmonics for Phase 2
- Synthetic data only tests "happy path"
- Real speech reveals algorithm weaknesses
- More convincing for user testing
- Better motivation for future ML approaches

### Fallback Test Cases
- Pure sine wave (validation)
- Harmonic series (450, 900, 1350 Hz)
- Violin note (reference for clean spectrum)

---

## Internal Architecture (Developer-Facing)

### Confidence Scores: Not Computed

**Decision**: Skip ConfidenceMetrics entirely in Phase 2

**Rationale**:
- User feedback indicates not useful for musical decisions
- Saves 50ms per frame in processing
- Can be added in Phase 4+ if needed for ML

**Code Impact**:
```rust
// Remove from peaks.rs
// pub struct ConfidenceMetrics { ... }  ← DELETE

// Partial struct still has confidence field (can be set to 1.0)
pub struct Partial {
    pub partial_id: PartialId,
    pub frequency_hz: f32,
    pub amplitude: f32,
    pub phase_radians: Option<f32>,
    pub confidence: f32,  // Set to 1.0 (or omit in Phase 2)
    pub track_id: Option<TrackId>,
}

// In pipeline:
partial.confidence = 1.0;  // Not computed
```

**Serialization remains unchanged** (UI doesn't see it, but field exists)

---

## React Frontend: Spectrogram Visualization

### Component: SpectrogramDisplay

```typescript
export interface SpectrogramProps {
  analysis: Analysis;
  frequencyMin: number;      // 20 Hz default
  frequencyMax: number;      // 20000 Hz default
  topNPartials: number;      // 15 default
}

export const SpectrogramDisplay: React.FC<SpectrogramProps> = ({
  analysis,
  frequencyMin,
  frequencyMax,
  topNPartials,
}) => {
  // 1. Create canvas (SVG or Canvas API for performance)
  // 2. For each frame:
  //    - Get top N partials in frequency range
  //    - Calculate pixel position: time × log(frequency)
  //    - Color by amplitude using viridis colormap
  // 3. Draw as heatmap grid
};

// Helper: Frequency to log scale
const frequencyToPixel = (
  freq: number,
  pixelWidth: number,
  freqMin: number,
  freqMax: number
): number => {
  const logMin = Math.log(freqMin);
  const logMax = Math.log(freqMax);
  const logFreq = Math.log(freq);
  return ((logFreq - logMin) / (logMax - logMin)) * pixelWidth;
};

// Helper: Amplitude to viridis color
const amplitudeToViridis = (amplitude: number): string => {
  // 0.0 → "#440154" (dark purple)
  // 0.5 → "#31688e" (blue)
  // 1.0 → "#fde724" (yellow)
  // Use viridis.js library or implement lookup table
};
```

### Interactive Features (Phase 2)
- Timeline scrubber (jump to frame)
- Zoom in/out (time and frequency axes)
- Hover to show partial details
- Frequency/Top N sliders to filter

### Not in Phase 2
- Playback synchronization (Phase 3)
- Editing partials (Phase 4)
- Transformation visualization (Phase 5)

---

## Performance Requirements

### Spectrogram Rendering
- **Canvas size**: 800px wide × 400px high
- **Target FPS**: 60 (smooth scrubbing)
- **Canvas library**: Use `<canvas>` with offscreen rendering for performance

**Optimization Strategy**:
- Render spectrogram as static image initially
- Cache color-mapped pixels
- Re-render only when filters change

---

## Cargo Dependencies: Refined

```toml
[dependencies]
# Audio I/O
hound = "3.4"              # WAV loading only (Phase 2)

# FFT Analysis
fftw = "0.13"              # FFTW wrapper
ndarray = "0.15"           # Arrays for spectral data

# Algorithms
munkres = "0.4"            # Hungarian algorithm
rayon = "1.7"              # Parallelization (optional)

# Domain Model
uuid = { version = "1.0", features = ["v4", "serde"] }
chrono = "0.4"             # Timestamps
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"         # Serialization

# Tauri/Async
tokio = { version = "1", features = ["full"] }
tauri = "1.0"              # Already in project

# Utils
tracing = "0.1"            # Logging for analysis
ndarray-linalg = { version = "0.14", features = ["openblas-static"] }  # Optional
```

**NOT INCLUDED**:
- aubio-sys (use pure Rust peak detection + Hungarian for now, aubio deferred to Phase 3)
- Vibrato detection libraries (not in Phase 2)
- ML frameworks (Phase 4+)

---

## Modified Analysis Pipeline (Updated for Phase 2)

```
AudioFile
   ↓
Load WAV (hound)
   ↓
Apply Window (Hann)
   ↓
Compute FFT (FFTW) → ComplexSpectrum
   ↓
Pick Peaks → PeakCandidate[]
   - Find local maxima
   - Parabolic frequency interpolation
   - Magnitude threshold filtering
   - Return sorted by amplitude
   ↓
Track Partials (Hungarian) → PartialTrack[]
   - Optimal frame-to-frame assignment
   - Track birth/continuation/death
   - Assign TrackId
   ↓
Build SpectralFrame[]
   - Assign PartialId per partial
   - Set confidence = 1.0
   - Compute total_energy
   ↓
Analysis {
  id, source_id, frames, parameters, metadata
}
```

**Key Change**: Remove confidence scoring stage (confidence always 1.0)

---

## Test Files Plan

### Download/Create
1. **Speech sample**: 5-10 second real speech (female or male voice)
   - Source: Common Voice dataset or record own
   - Format: WAV, mono, 44.1kHz
   - Save as: `test-audio/speech.wav`

2. **Harmonic reference**: Pure sine or harmonic series
   - For validation: 440 Hz sine (1 sec)
   - For testing: 440 + 880 + 1320 Hz (harmonics, overlapping)

3. **Violin note**: Clean, single-note harmonic content
   - For reference: Well-known analysis target
   - Save as: `test-audio/violin.wav`

### Test Strategy
```rust
#[test]
fn test_speech_analysis() {
    let audio = load_test_file("test-audio/speech.wav");
    let analysis = analyze(audio, default_params());
    
    // Verify:
    assert!(analysis.frames.len() > 100);           // Enough frames
    for frame in &analysis.frames {
        assert!(!frame.partials.is_empty());        // All frames have partials
        assert!(frame.total_energy > 0.0);          // Energy is positive
    }
}
```

---

## Deliverables Checklist (Phase 2 Updated)

### Week 1
- [ ] Domain structures (Partial, SpectralFrame, Analysis)
- [ ] Audio loader (WAV via hound)
- [ ] Windowing pipeline (Hann window)
- [ ] FFT wrapper (FFTW)
- [ ] Peak detection (local maxima + interpolation)
- [ ] 50+ unit tests

### Week 2
- [ ] Peak interpolation refinement (parabolic fit)
- [ ] Hungarian tracking implementation
- [ ] Partial track management
- [ ] Integration tests on real audio
- [ ] 100+ tests total

### Week 3
- [ ] Pipeline orchestration
- [ ] Tauri IPC commands
- [ ] React SpectrogramDisplay component
- [ ] Viridis color mapping
- [ ] Log-frequency axis
- [ ] Frequency range + Top N filters

### Week 4
- [ ] Performance optimization
- [ ] Cross-platform build testing
- [ ] Documentation + examples
- [ ] Ready for user testing

---

## Success Criteria (Updated)

✅ **Week 1 Completion**:
- Domain structures working (serde roundtrip verified)
- WAV files loading correctly
- FFT producing expected results
- 50+ unit tests passing

✅ **Week 2 Completion**:
- Peaks detected on speech audio
- Partials tracked across frames
- Real audio integration test passing
- 100+ tests passing

✅ **Week 3 Completion**:
- Full pipeline working
- Spectrogram renders in React
- Frequency/Top N filters functional
- <5 second analysis time for 10s audio
- Log-frequency axis working

✅ **Week 4 Completion**:
- 150+ tests passing
- Performance optimized
- 3 platforms building successfully
- Ready for user feedback

---

## Implementation Notes

### No Confidence Scoring
- Saves development time (1-2 days)
- Saves processing time (~50ms per analysis)
- Can be added later if needed
- Partial.confidence field set to 1.0

### No aubio in Phase 2
- Use simpler peak detection (local maxima + parabolic fit)
- Hungarian tracking (custom implementation)
- aubio integration deferred to Phase 3
- Decision: Move faster now, add sophistication based on testing

### Audio Format Support
- **Phase 2**: WAV only (via hound)
- **Phase 3+**: MP3, FLAC support

### FFT Parameters
- **Fixed in Phase 2**: 2048 FFT, 512 hop, Hann window
- **User-tunable in Phase 3**: FFT size, hop size, window type

---

## Next Immediate Steps

1. Create Git branch: `feature/phase-2-analysis`
2. Update Cargo.toml with refined dependencies
3. Create module structure (analysis/*, audio/*)
4. Download/create test audio files
5. Begin Step 1 (domain.rs) implementation

Ready to start coding Week 1 upon your approval!

---

Generated: January 2026
