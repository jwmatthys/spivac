# SPIVAC Architecture Analysis

## 1. Current Architecture Overview

SPIVAC (Spectral Information Visual Aid for Composers) is a Processing-based application that visualizes spectral analysis data imported from Pure Data's Sigmund~ object. The application allows musicians to manipulate harmonic content mathematically and view transformations in pitch space.

### 1.1 Data Flow in Original Implementation

```
Audio File
    ↓
Pure Data (Sigmund~ Analysis)
    ↓
Text File (.txt)
    ↓
Processing (Parse) → Visualization
    ↓
User Manipulation (UI controls)
    ↓
Export Results
```

## 2. Data Format Analysis

### 2.1 Supported Input Formats

The application supports three analysis file formats:

#### **Format 1: Sigmund/SPEAR Format** (most common)
```
[header info]
[metadata]
[metadata]
[metadata lines 1-2]
dataSize [N]
[empty line]
[N lines of frame data]

Frame format:
  time[s] numPartials [freq1 amp1 confidence1 freq2 amp2 confidence2 ...]

Example:
  0.0 3 440.5 0.95 0.9 880.3 0.87 0.8 1320.1 0.76 0.7
```

#### **Format 2: SpIVAC Export Format** (re-import)
```
SpIVAC: [filepath]
[empty line]
TIME: [time] sec -- SPECTRAL TRANSPOSITION: [params]
  Freq: [freq1] [freq2] [freq3] ...
  AMP: [amp1] [amp2] [amp3] ...
  MIDI: [midi1] [midi2] [midi3] ...
  Name: [note1] [note2] [note3] ...
[empty line]
[repeat for each frame]
```

#### **Format 3: Pure Data Format** (pd-spivac)
```
pd-spivac
[N frames]
time numPartials [freq1 amp1 ??1 freq2 amp2 ??2 ...]
time numPartials [freq1 amp1 ??1 freq2 amp2 ??2 ...]
...
```

The confidence/phase field is parsed but not currently displayed in the UI.

### 2.2 Data Structure

```java
class Parse {
  int dataSize;              // Number of time frames
  int maxPartials;           // Maximum partials across all frames
  float[][] freq;            // [frame][partial] frequency in Hz
  float[][] amp;             // [frame][partial] amplitude (0-1 normalized)
  float[] time;              // Time in seconds for each frame
  float[] contour;           // Sum of amplitudes per frame
  float fMax, fMin;          // Frequency bounds
  float aMax, aMin;          // Amplitude bounds
  float maxContour;          // Maximum contour value
}
```

**Key observation**: Partials are sorted by **amplitude descending** (highest amplitude first) via QSort2, not by frequency order.

## 3. Visualization Architecture

### 3.1 Display Modes

The application supports three viewing modes (spacebar toggles):

| Mode | Display | Usage |
|------|---------|-------|
| **0: Frequency** | Raw Hz values | "freq" label shown |
| **1: MIDI** | MIDI key numbers (0-127) | "midi" label shown |
| **2: Note Names** | C4, Eb5, etc. + cent deviation | "name" label shown, shows deviation |

### 3.2 Visual Elements

**Upper Panel (Spectrum Timeline):**
- Shows contour (summed amplitudes) across all frames
- Current frame marked with vertical white line
- Interactive: left-click to select frame

**Lower Panel (Partial Display):**
- 16-30 partials displayed as animated text
- Size = amplitude (larger = louder)
- Color gradient: yellow (partial 0) → red (partial N)
- Selected partial highlighted in white
- Y-position = frequency (logarithmic scale)
- X-position = partial index

**Pivot Line (optional):**
- Horizontal reference line when pivot ≠ 0
- Used for relative frequency operations

### 3.3 Animation System

```java
Integrator[] xpos;    // Animated X positions
Integrator[] ypos;    // Animated Y positions
Integrator[] tsize;   // Animated text sizes
```

Smooth interpolation between target positions creates fluid visual feedback.

## 4. Frequency Transformation Engine

### 4.1 Manipulation Parameters

The application implements four transformation operations:

```
manipulate(frequency) {
  val = frequency + manipAdd          // Additive shift
  val = val - pivot                   // Center around pivot
  val *= manipMult                    // Multiply by ratio
  val = sign(val) * |val|^manipExp    // Apply exponent
  val = val + pivot                   // Re-center
  return constrain(val, 0, 20000)
}
```

**Parameters:**
- **pivot**: Center frequency for relative operations
- **manipAdd**: Hz offset
- **manipMult**: Frequency ratio (1.0 = no change, 2.0 = double)
- **manipExp**: Exponent (1.0 = linear, >1 = compressed, <1 = stretched)

### 4.2 Pitch Conversion Functions

**Frequency ↔ MIDI key number:**
```
MIDI = 69 + 12 * log2(freq / 440)
Freq = 440 * 2^((MIDI - 69) / 12)
```

**Pitch Names:**
- Based on MIDI key mod 12: C, C#, D, Eb, E, F, F#, G, G#, A, Bb, B
- Octave numbers from MIDI key: (MIDI / 12) - 1
- Cent deviation: 100 * (MIDI - round(MIDI))

**Example outputs:**
- 440 Hz → MIDI 69 → "A4" with ±0 cents
- 466.16 Hz → MIDI 70 → "Bb4" with -49 cents
- 275 Hz → MIDI 51 → "Eb3" with ±0 cents

### 4.3 Logarithmic Display Scaling

Frequencies are displayed on a logarithmic scale:
```
displayY = map(log(freq), log(20), log(20000), height, divider)
```

This creates uniform visual spacing of semitones regardless of register.

## 5. User Interaction Model

### 5.1 Keyboard Controls

| Key | Action |
|-----|--------|
| **h/H** | Toggle help screen |
| **s/S** | Toggle sound playback |
| **SPACE** | Cycle display mode (freq → midi → name) |
| **t/T** | Snap selected partial to nearest tempered semitone |
| **p/P** | Set pivot to selected partial's frequency |
| **r/R** | Reset all transformations (pivot=0, add=0, mult=1, exp=1) |
| **UP** | Increase number of displayed partials |
| **DOWN** | Decrease number of displayed partials |
| **LEFT/RIGHT** | Move to previous/next frame (when timeline selected) |
| **x/X** | Export current frame to file |
| **q/Q/ESC** | Quit |

### 5.2 Mouse Interaction

- **Left-click timeline**: Select frame or toggle timeline focus
- **Left-click partial**: Select partial for manipulation
- **Right-click**: Export frame to file
- **Mouse move over timeline**: Show crosshair cursor

### 5.3 GUI Controls (ControlP5)

| Control | Range | Function |
|---------|-------|----------|
| Load | Button | Select analysis file |
| Help | Button | Show instructions |
| pivotBox | 0-5000 | Set pivot frequency |
| addBox | ±∞ | Additive Hz offset |
| multBox | 0-10 | Frequency ratio multiplier |
| expBox | 0-3 | Exponent for nonlinear scaling |

## 6. Audio Playback

**Current Implementation:**
- Uses Beads library OscillatorBank
- 30 sine-wave oscillators maximum
- Dynamic frequency/amplitude update each frame
- Amplitude normalized relative to maximum in current frame

**Limitations:**
- No actual audio file playback
- No pitch-matched playback
- Oscillators only used during interactive playback

## 7. File I/O

### 7.1 Export Format

Right-click or press 'x' to append current frame to output file:

```
SpIVAC: [input filepath]

TIME: 0.52 sec. -- SPECTRAL TRANSPOSITION: Pivot: 440, Addition: 0, Multiplication: 1.5, Exponent: 1
  Freq: 440.5 880.3 1320.1
  AMP: 0.95 0.87 0.76
  MIDI: 69 81 86
  Name: A4(0.00) A5(-2.33) F#6(+13.44)

[repeat for each exported frame]
```

### 7.2 Re-import Capability

Exported SpIVAC files can be re-imported and edited further, allowing iterative refinement.

## 8. Essential Application Behaviors to Preserve

### 8.1 Musical Workflow

1. **Freeze-frame editing**: Ability to select a single spectral frame and manipulate it independently
2. **Relative transposition**: Pivot-based operations create proportional, musical transformations
3. **Partial selection**: Individual partial manipulation and snapping to temperament
4. **Multi-mode visualization**: Frequency/MIDI/note-name toggling is essential
5. **Iterative refinement**: Export → reimport → transform → export workflow

### 8.2 Mathematical Operations

1. **Logarithmic frequency space**: Semitones appear uniformly distributed visually
2. **Confidence/phase preservation**: Imported as optional data
3. **Partial sorting by amplitude**: Highest amplitude rendered first (visual priority)
4. **Amplitude-driven sizing**: Visual hierarchy based on spectral prominence

### 8.3 User Experience

1. **Real-time feedback**: Changes to parameters instantly update visualization
2. **Smooth animation**: Integrator-based interpolation prevents jarring visual jumps
3. **Click-to-select workflow**: Partial selection via proximity
4. **Keyboard-driven**: Power-user operations via single-key shortcuts

## 9. Sigmund~ Analysis Algorithms (What to Replace)

### 9.1 What Sigmund~ Does (High Level)

The Pure Data Sigmund~ object performs offline analysis to extract:
1. FFT-based spectral analysis
2. Partial detection (peak picking in STFT bins)
3. Amplitude normalization
4. Optional: phase tracking across frames
5. Optional: confidence scoring (reliability of detection)

### 9.2 Which Parts Are Actually Used

**Currently used:**
- Partial frequencies (Hz)
- Partial amplitudes (normalized 0-1)
- Time frames at regular intervals
- Number of partials per frame

**Currently ignored:**
- Phase information (available but not displayed)
- Confidence scores (available but not displayed)
- FFT bin information or harmonic relationship data

**Desirable (not currently provided):**
- Fundamental frequency detection
- Partial tracking across frames (which partial maps to which over time)
- Vibratos/modulation information

## 10. Architecture Recommendations

### 10.1 Analysis Engine Candidates

| Library | Pros | Cons | Recommendation |
|---------|------|------|---|
| **aubio (Rust bindings)** | Mature, C core, partial tracking, f0 detection | C FFI, less idiomatic Rust | ✅ **Primary choice** |
| **Essentia** | Comprehensive, production-quality | C++ FFI, complex dependency | Secondary |
| **RustDSP ecosystem** | Pure Rust, modern | Limited partial extraction | For synthesis/modeling |
| **FFTW + handwritten** | Full control, optimized | Development effort, maintenance burden | Not recommended |
| **Reimplement Sigmund~** | Exact original behavior | Highest development cost | Not recommended |

**Recommendation: Use aubio** (specifically `aubio-rs` bindings) for spectral analysis and partial extraction, supplemented with handwritten peak-picking and partial tracking.

### 10.2 Data Model Design

```rust
pub struct AnalysisFrame {
    pub timestamp_seconds: f32,
    pub sample_index: usize,
    pub partials: Vec<Partial>,
    pub total_energy: f32,
}

pub struct Partial {
    pub frequency_hz: f32,
    pub amplitude: f32,
    pub phase_radians: Option<f32>,        // Optional phase tracking
    pub confidence: f32,                   // 0.0-1.0
    pub partial_number: Option<u32>,       // For harmonic tracking
}

pub struct Analysis {
    pub frames: Vec<AnalysisFrame>,
    pub sample_rate: u32,
    pub duration_seconds: f32,
    pub metadata: AnalysisMetadata,
}

pub struct AnalysisMetadata {
    pub source_file: String,
    pub analysis_date: String,
    pub algorithm: String,
    pub parameters: AnalysisParameters,
}

pub struct AnalysisParameters {
    pub fft_size: usize,
    pub hop_size: usize,
    pub min_frequency: f32,
    pub max_frequency: f32,
    pub num_partials: usize,
}
```

### 10.3 Transformation Engine

Implement the existing manipulation functions identically:

```rust
pub fn transform_frequency(
    freq: f32,
    pivot: f32,
    add_hz: f32,
    mult_ratio: f32,
    exponent: f32,
) -> f32 {
    let mut val = freq + add_hz;
    val -= pivot;
    val *= mult_ratio;
    let val = if val >= 0.0 {
        val.powf(exponent)
    } else {
        -(-val).powf(exponent)
    };
    val + pivot
}

pub fn freq_to_midi(freq: f32) -> f32 {
    69.0 + 12.0 * (freq / 440.0).log2()
}

pub fn midi_to_freq(midi: f32) -> f32 {
    440.0 * 2.0_f32.powf((midi - 69.0) / 12.0)
}

pub fn midi_to_note_name(midi: i32) -> (String, i32, f32) {
    let notes = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"];
    let note_num = midi % 12;
    let octave = (midi / 12) - 1;
    let midi_f = midi as f32;
    let nearest = midi_f.round();
    let cents = 100.0 * (midi_f - nearest);
    
    (notes[note_num as usize].to_string(), octave, cents)
}
```

### 10.4 Visualization Architecture

**Frontend: React/TypeScript**
- Canvas/WebGL rendering for spectrograms
- Real-time parameter controls
- Timeline/scrubber for frame selection
- Three display modes (frequency/MIDI/note-name)

**Backend: Rust via Tauri IPC**
- Analysis processing
- File I/O
- Transformation calculations
- Audio playback coordination

## 11. Technology Stack Recommendation

### 11.1 Final Architecture: **Tauri + Rust + React**

**Why this stack:**

| Component | Choice | Rationale |
|-----------|--------|-----------|
| **Desktop Framework** | Tauri | Lightweight, small binaries, Rust backend, cross-platform (macOS/Windows/Linux) |
| **Backend** | Rust | Performance, type safety, FFI to C libraries, maintainability |
| **Frontend** | React + TypeScript | Responsive UI, state management, visualization libraries (D3, Plotly) |
| **Analysis Engine** | aubio (Rust bindings) | Mature spectral analysis, partial extraction, f0 detection |
| **Audio Playback** | Cpal (Rust) | Cross-platform, works with Tauri |
| **Visualization** | Canvas API + custom WebGL | Smooth animation, real-time updates |
| **IPC** | Tauri invoke/listen | Type-safe, fast, built-in |

### 11.2 Why Not Alternatives?

| Alternative | Reason |
|-------------|--------|
| **Pure Rust UI (egui)** | Smaller distribution, but less polished UI for musical app |
| **JUCE** | C++, complex build system, overkill for this application |
| **Electron + Node** | Larger binaries, slower startup, less efficient for DSP |
| **Qt** | Complex build, C++, less idiomatic for Rust backend |

### 11.3 Build Strategy

**Cross-platform CI/CD via GitHub Actions:**
- **macOS (ARM64)**: Builds universal binary (or ARM64-only as requested)
- **Windows**: Builds NSIS installer
- **Linux**: Builds AppImage and .deb package
- **Releases**: Automatic on git tag push

## 12. Project Structure (Recommended)

```
spivac/
├── src-tauri/                    # Rust backend
│   ├── src/
│   │   ├── main.rs              # Tauri entry point
│   │   ├── analysis/
│   │   │   ├── mod.rs           # Analysis module
│   │   │   ├── aubio_wrapper.rs # aubio FFI
│   │   │   └── partial_tracking.rs
│   │   ├── transform/
│   │   │   ├── mod.rs
│   │   │   └── frequency.rs     # Frequency transformation
│   │   ├── io/
│   │   │   ├── mod.rs
│   │   │   ├── import.rs        # File import logic
│   │   │   └── export.rs        # File export logic
│   │   └── audio/
│   │       ├── mod.rs
│   │       └── playback.rs      # Audio playback via Cpal
│   └── Cargo.toml
├── src/                          # React frontend
│   ├── components/
│   │   ├── Spectrogram.tsx       # Timeline/contour view
│   │   ├── PartialDisplay.tsx    # Partial rendering
│   │   ├── Controls.tsx          # Parameter sliders
│   │   └── ModeSelector.tsx      # Freq/MIDI/Name toggle
│   ├── state/
│   │   └── analysis.ts           # State management
│   ├── utils/
│   │   └── frequency.ts          # Frontend frequency utils
│   └── App.tsx
├── docs/
│   ├── 01-ARCHITECTURE-ANALYSIS.md
│   ├── 02-MIGRATION-GUIDE.md
│   ├── 03-DEVELOPMENT-GUIDE.md
│   └── API.md
├── .github/workflows/
│   ├── build.yml                 # Main build
│   └── release.yml               # Release on tag
├── src-tauri/tauri.conf.json
├── package.json
└── README.md
```

## 13. Implementation Phases

**Phase 1: Proof of Concept**
- [ ] Create Tauri project skeleton
- [ ] Implement aubio analysis wrapper
- [ ] Parse legacy SPEAR/SpIVAC import formats
- [ ] Basic React UI with controls
- [ ] Render spectrum as text overlay (like original)

**Phase 2: Visualization**
- [ ] Canvas-based spectrogram rendering
- [ ] Real-time partial display with animation
- [ ] Timeline/contour view
- [ ] Display mode toggling (freq/MIDI/name)

**Phase 3: Interactivity**
- [ ] Parameter controls (pivot, add, mult, exp)
- [ ] Partial selection and manipulation
- [ ] Keyboard shortcuts
- [ ] Audio playback via Cpal

**Phase 4: Polish & Delivery**
- [ ] Export functionality
- [ ] Re-import of exported files
- [ ] GitHub Actions CI/CD
- [ ] Automated release builds
- [ ] Documentation

## 14. Risks & Mitigation

| Risk | Mitigation |
|------|-----------|
| **aubio-rs bindings incomplete** | Have backup plan to FFI directly to libaubio |
| **Performance under 10K+ partials** | WebGL rendering, partial culling, Rust-side filtering |
| **Cross-platform audio issues** | Use Cpal, test early on all platforms |
| **State synchronization** | Use Redux-like state management, Tauri IPC transactions |
| **Partial tracking complexity** | Start with simple amplitude tracking, add sophistication later |

## 15. Reverse Engineering Summary

The original SPIVAC is fundamentally:
1. **A spectral editor**: Frame-based selection and manipulation
2. **A pitch workspace**: Frequency display in musical (MIDI/note) space
3. **A mathematical tool**: Non-linear transformations on frequency data
4. **An export engine**: Iterative refinement through export/re-import

The new architecture should:
- Bring audio analysis in-process (eliminating Pure Data dependency)
- Preserve the freeze-frame workflow
- Maintain identical mathematical transformations
- Enhance visualization (real-time, smoother)
- Add real audio playback integration
- Support faster iteration (no file format conversions)

The musical workflow and algorithms are the most important aspects to preserve; the UI framework and analysis backend are implementation details.
