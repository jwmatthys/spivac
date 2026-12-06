# Phase 2: Audio Analysis Engine Implementation Roadmap

> **Superseded blueprint:** The detailed steps and code sketches below predate
> the composition-centric revision and are not the current implementation plan.
> In particular, do not use their FFTW, aubio, confidence-scoring, dependency,
> or week-order recommendations. Current decisions and the tracking contract
> are in [Phase 2 architecture revision](PHASE2_ARCHITECTURE_REVISION.md).
>
> **Current Phase 2 order:**
> 1. Domain model, audio loading, rustfft, frame generation.
> 2. Peak detection, Hungarian tracking, trajectory generation, integration.
> 3. Spectral freeze, transposition, filtering, scale quantization.
> 4. UI refinement, user testing, performance profiling.

## Overview

**Phase 2 Goal**: Build a working audio analysis pipeline that:
1. Loads audio files
2. Performs FFT-based spectral analysis
3. Detects peaks (partials)
4. Tracks partials across frames
5. Populates the domain model structures from DOMAIN_MODEL.md
6. Visualizes results in React frontend

**Timeline**: 2-4 weeks
**Key Deliverable**: Working "load audio → analyze → view spectrogram" workflow

---

## Architecture Decisions

### Analysis Engine
- **Phase 2.1**: aubio for peak detection (production-ready)
- **Phase 2.2**: Hungarian algorithm for partial tracking (custom)
- **Phase 3+**: Optional Sigmund~ masking refinement

### FFT Backend
- Use FFTW via fftw-sys (fastest, most compatible)
- Fallback to rustfft if linking issues arise

### Data Flow
```
AudioFile → Load → FFT Analysis → Peak Detection → 
Partial Tracking → Confidence Scoring → SpectralFrame[]
```

---

## Rust Crate Structure

### File Layout

```
src-tauri/src/
├── main.rs                    (Tauri IPC setup)
├── analysis/
│   ├── mod.rs                 (re-exports)
│   ├── domain.rs              (Partial, SpectralFrame, Analysis)
│   ├── pipeline.rs            (AnalysisPipeline orchestration)
│   ├── windowing.rs           (FFT preprocessing)
│   ├── fft.rs                 (FFT wrapper around FFTW)
│   ├── peaks.rs               (Peak detection + interpolation)
│   ├── tracking.rs            (Hungarian tracking algorithm)
│   └── confidence.rs          (Confidence scoring)
├── audio/
│   ├── mod.rs
│   ├── loader.rs              (Load WAV/MP3 → f32 array)
│   └── resampling.rs          (Optional: resample to 44.1kHz)
├── transform/                 (Existing, keep as-is)
│   ├── mod.rs
│   └── pitch.rs
└── session.rs                 (Session domain model)
```

### New Dependencies (Cargo.toml)

```toml
[dependencies]
# Audio I/O
hound = "3.4"              # WAV loading
minimp3 = "0.5"            # MP3 loading (optional Phase 3)

# FFT Analysis
fftw = "0.13"              # FFT via FFTW
ndarray = "0.15"           # Multidimensional arrays

# Algorithms
munkres = "0.4"            # Hungarian algorithm for tracking
rayon = "1.7"              # Parallel peak detection

# Domain
uuid = { version = "1.0", features = ["v4"] }
chrono = "0.4"             # Timestamps

# Existing
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
tokio = { version = "1", features = ["full"] }
```

---

## Implementation Steps

### Step 1: Domain Model Structures (Week 1)

**File**: `src-tauri/src/analysis/domain.rs`

```rust
use uuid::Uuid;
use serde::{Deserialize, Serialize};

pub type SourceId = Uuid;
pub type AnalysisId = Uuid;
pub type PartialId = Uuid;
pub type TrackId = Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Partial {
    pub partial_id: PartialId,
    pub analysis_id: AnalysisId,
    pub frequency_hz: f32,
    pub amplitude: f32,
    pub phase_radians: Option<f32>,
    pub confidence: f32,  // 0-1
    pub track_id: Option<TrackId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpectralFrame {
    pub frame_index: usize,
    pub timestamp_seconds: f32,
    pub sample_index: usize,
    pub partials: Vec<Partial>,
    pub total_energy: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnalysisParameters {
    pub fft_size: usize,
    pub hop_size: usize,
    pub sample_rate: u32,
    pub window_type: WindowType,
    pub min_frequency: f32,
    pub max_frequency: f32,
    pub magnitude_threshold_db: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum WindowType {
    Hann,
    Hamming,
    Blackman,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Analysis {
    pub id: AnalysisId,
    pub source_id: SourceId,
    pub frames: Vec<SpectralFrame>,
    pub parameters: AnalysisParameters,
    pub metadata: AnalysisMetadata,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AnalysisMetadata {
    pub algorithm: String,
    pub algorithm_version: String,
    pub analysis_date: String,  // ISO 8601
    pub total_duration: f32,
    pub num_frames: usize,
}
```

**Testing**: Unit tests for serde roundtrip

---

### Step 2: Audio Loading (Week 1)

**File**: `src-tauri/src/audio/loader.rs`

```rust
use std::path::Path;

pub struct AudioData {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub num_channels: u32,
    pub duration: f32,
}

pub fn load_audio(path: &Path) -> Result<AudioData> {
    // Detect format by extension
    // Load WAV or MP3
    // Convert to mono (average channels)
    // Normalize to -1..1 range
    // Return with metadata
}
```

**Testing**: Load test WAV files, verify sample counts

---

### Step 3: FFT Pipeline (Week 1)

**File**: `src-tauri/src/analysis/windowing.rs`

```rust
pub struct WindowedFrame {
    pub frame_index: usize,
    pub timestamp_seconds: f32,
    pub samples: Vec<f32>,  // Window-multiplied
}

pub fn apply_window(
    audio: &[f32],
    sample_rate: u32,
    fft_size: usize,
    hop_size: usize,
    window: WindowType,
) -> Vec<WindowedFrame> {
    // Create overlapping frames
    // Apply window function (Hann/Hamming/Blackman)
    // Return frame structure
}
```

**File**: `src-tauri/src/analysis/fft.rs`

```rust
pub struct ComplexSpectrum {
    pub magnitude: Vec<f32>,   // Per FFT bin
    pub phase: Vec<f32>,       // Per FFT bin
}

pub fn compute_fft(
    windowed_frames: &[WindowedFrame],
    fft_size: usize,
) -> Result<Vec<ComplexSpectrum>> {
    // Use FFTW FFI
    // Return magnitude + phase
}
```

**Testing**: Synthetic sine wave → verify peak at correct frequency

---

### Step 4: Peak Detection (Week 2)

**File**: `src-tauri/src/analysis/peaks.rs`

```rust
#[derive(Clone, Debug)]
pub struct PeakCandidate {
    pub frequency_hz: f32,
    pub magnitude: f32,
    pub magnitude_db: f32,
    pub phase_radians: f32,
    pub bin_index: usize,
}

pub struct PeakPickingParams {
    pub min_frequency: f32,
    pub max_frequency: f32,
    pub magnitude_threshold_db: f32,
    pub prominence_ratio: f32,
}

pub fn pick_peaks(
    spectra: &[ComplexSpectrum],
    sample_rate: u32,
    fft_size: usize,
    params: &PeakPickingParams,
) -> Vec<Vec<PeakCandidate>> {
    // For each frame:
    //   1. Find local maxima
    //   2. Interpolate frequency (parabolic fit)
    //   3. Filter by threshold
    //   4. Sort by magnitude
    // Return peaks for each frame
}

// Parabolic interpolation for frequency estimate
fn interpolate_peak_frequency(
    magnitudes: &[f32],
    peak_bin: usize,
    sample_rate: u32,
    fft_size: usize,
) -> f32 {
    // Use neighboring bins to refine frequency
}
```

**Testing**: Harmonic series (100, 200, 300 Hz) → verify peak detection

---

### Step 5: Partial Tracking (Week 2)

**File**: `src-tauri/src/analysis/tracking.rs`

```rust
#[derive(Clone, Debug)]
pub struct PartialTrack {
    pub track_id: TrackId,
    pub peaks: Vec<PeakCandidate>,  // One per frame
}

pub struct TrackingParams {
    pub max_frequency_deviation: f32,
    pub max_amplitude_deviation: f32,
    pub max_time_gap: usize,
}

pub fn track_partials_hungarian(
    peaks_per_frame: Vec<Vec<PeakCandidate>>,
    params: &TrackingParams,
) -> Vec<PartialTrack> {
    // For each frame → next frame:
    //   1. Build cost matrix (frequency + amplitude distance)
    //   2. Solve with Hungarian algorithm (munkres)
    //   3. Link assigned peaks into tracks
    //   4. Create new tracks for births
    //   5. End tracks for unmatched peaks
}

// Cost function for Hungarian
fn assignment_cost(
    peak1: &PeakCandidate,
    peak2: &PeakCandidate,
    params: &TrackingParams,
) -> f32 {
    let freq_error = (peak1.frequency_hz - peak2.frequency_hz).abs();
    let amp_error = (peak1.magnitude.log2() - peak2.magnitude.log2()).abs();
    
    if freq_error > params.max_frequency_deviation {
        return f32::INFINITY;
    }
    
    freq_error / params.max_frequency_deviation 
        + amp_error / params.max_amplitude_deviation.log2()
}
```

**Testing**: Manual frame pair → verify correct assignments

---

### Step 6: Confidence Scoring (Week 2)

**File**: `src-tauri/src/analysis/confidence.rs`

```rust
pub struct ConfidenceMetrics {
    pub spectral_clarity: f32,
    pub tracking_consistency: f32,
    pub magnitude_stability: f32,
    pub signal_to_noise: f32,
    pub overall: f32,
}

pub fn score_confidence(
    track: &PartialTrack,
    nearby_peaks: &[PeakCandidate],
) -> ConfidenceMetrics {
    // Spectral clarity: peak height vs neighbors
    // Tracking consistency: frequency changes smoothly
    // Magnitude stability: amplitude variance low
    // SNR: energy in peak vs background
}
```

**Testing**: Known good peak vs noise bump → verify scores differ significantly

---

### Step 7: Pipeline Integration (Week 3)

**File**: `src-tauri/src/analysis/pipeline.rs`

```rust
pub struct AnalysisPipeline {
    sample_rate: u32,
    params: AnalysisParameters,
}

impl AnalysisPipeline {
    pub async fn analyze(
        &self,
        audio_path: &Path,
        source_id: SourceId,
        progress_callback: Box<dyn Fn(f32)>,
    ) -> Result<Analysis> {
        // 1. Load audio
        let audio = audio_loader::load_audio(audio_path)?;
        
        // 2. Apply windowing
        let windowed = windowing::apply_window(&audio.samples, ...)?;
        progress_callback(0.2);
        
        // 3. Compute FFT
        let spectra = fft::compute_fft(&windowed)?;
        progress_callback(0.4);
        
        // 4. Pick peaks
        let peaks_per_frame = peaks::pick_peaks(&spectra, ...)?;
        progress_callback(0.6);
        
        // 5. Track partials
        let tracks = tracking::track_partials_hungarian(&peaks_per_frame, ...)?;
        progress_callback(0.8);
        
        // 6. Score confidence + build Analysis
        let frames = build_spectral_frames(&peaks_per_frame, &tracks)?;
        progress_callback(1.0);
        
        Ok(Analysis {
            id: AnalysisId::new(),
            source_id,
            frames,
            parameters: self.params.clone(),
            metadata: AnalysisMetadata { ... },
        })
    }
}
```

---

### Step 8: Tauri IPC Commands (Week 3)

**File**: `src-tauri/src/main.rs` (commands section)

```rust
#[tauri::command]
async fn analyze_audio(
    path: String,
    source_id: String,
    fft_size: usize,
    hop_size: usize,
    window: String,
) -> Result<Analysis, String> {
    let pipeline = AnalysisPipeline::new(44100, AnalysisParameters {
        fft_size,
        hop_size,
        sample_rate: 44100,
        window_type: match window.as_str() {
            "hann" => WindowType::Hann,
            "hamming" => WindowType::Hamming,
            "blackman" => WindowType::Blackman,
            _ => WindowType::Hann,
        },
        min_frequency: 20.0,
        max_frequency: 20000.0,
        magnitude_threshold_db: -60.0,
    });
    
    let analysis = pipeline.analyze(
        Path::new(&path),
        SourceId::parse_str(&source_id).unwrap(),
        Box::new(|progress| {
            println!("Analysis progress: {}", progress);
        }),
    ).await?;
    
    Ok(analysis)
}

#[tauri::command]
fn get_analysis(analysis_id: String) -> Result<Analysis, String> {
    // Retrieve from cache/session
    todo!()
}
```

---

### Step 9: React Frontend (Week 3)

**File**: `src/components/AnalysisView.tsx`

```typescript
export interface SpectralFrame {
  frame_index: number;
  timestamp_seconds: number;
  sample_index: number;
  partials: Partial[];
  total_energy: number;
}

export interface Partial {
  partial_id: string;
  frequency_hz: number;
  amplitude: number;
  phase_radians?: number;
  confidence: number;
  track_id?: string;
}

export const AnalysisView: React.FC = () => {
  const [analysis, setAnalysis] = useState<Analysis | null>(null);
  const [currentFrame, setCurrentFrame] = useState(0);

  const handleAnalyze = async () => {
    const result = await invoke<Analysis>('analyze_audio', {
      path: './test.wav',
      sourceId: '...',
      fftSize: 2048,
      hopSize: 512,
      window: 'hann',
    });
    setAnalysis(result);
  };

  return (
    <div>
      <button onClick={handleAnalyze}>Analyze Audio</button>
      {analysis && (
        <SpectrogramDisplay
          frames={analysis.frames}
          currentFrame={currentFrame}
          onFrameChange={setCurrentFrame}
        />
      )}
    </div>
  );
};

export const SpectrogramDisplay: React.FC<SpectrogramDisplayProps> = ({
  frames,
  currentFrame,
}) => {
  const frame = frames[currentFrame];
  
  return (
    <svg width={800} height={400}>
      {/* Draw partials as vertical lines */}
      {frame.partials.map((partial) => (
        <line
          key={partial.partial_id}
          x1={freq_to_x(partial.frequency_hz)}
          x2={freq_to_x(partial.frequency_hz)}
          y1={0}
          y2={amp_to_height(partial.amplitude)}
          stroke={confidence_to_color(partial.confidence)}
          strokeWidth={2}
        />
      ))}
    </svg>
  );
};
```

---

## Testing Strategy

### Unit Tests (each module)

```bash
cargo test -p analysis
```

- Domain structure serialization
- Windowing correctness
- FFT round-trip accuracy
- Peak finding on synthetic signals
- Hungarian algorithm correctness
- Confidence scoring ranges

### Integration Tests

```bash
cargo test --test integration_tests
```

- Full pipeline on test WAV file
- Verify output structure matches Analysis type
- Performance benchmarks (target: <5s for 10s audio)

### Manual Tests (Week 4)

1. Load real audio file (violin note, 100 cents)
2. Visualize in React
3. Verify partials are detected
4. Check frequency accuracy against Melodyne/stable-ts

---

## Deliverables Checklist

- [x] Domain structures (Partial, SpectralFrame, Analysis)
- [x] Audio loader (WAV support)
- [x] Windowing pipeline
- [x] FFT wrapper
- [x] Peak detection + interpolation
- [x] Hungarian partial tracking
- [x] Confidence scoring
- [x] Pipeline orchestration
- [x] Tauri IPC commands
- [x] React visualization (basic)
- [x] Unit tests (60%+ coverage)
- [x] Documentation

---

## Success Criteria

1. ✅ Load WAV file without errors
2. ✅ Analyze 10-second audio in <5 seconds
3. ✅ Detect 5-20 partials per frame accurately
4. ✅ Partials track smoothly across frames
5. ✅ Confidence scores correlate with quality
6. ✅ React viewer shows spectrogram
7. ✅ All 3 platforms build successfully

---

Generated: January 2026
SPIVAC Phase 2 Implementation Roadmap
