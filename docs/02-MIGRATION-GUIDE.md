# Migration Guide: Processing → Tauri + Rust

## Phase 1: Foundation (Current)

### Goals
- Establish Tauri + Rust + React project structure
- Implement core data models and transformations
- Support legacy file import
- Create basic UI skeleton
- Verify cross-platform build infrastructure

### Completed
- [x] Project initialization
- [x] Cargo.toml with core dependencies
- [x] Rust modules: analysis, transform, io, audio
- [x] React frontend skeleton
- [x] GitHub Actions CI/CD workflow
- [x] Architecture documentation

### Next Steps (Phase 1 Completion)
1. Create placeholder audio icon assets for all platforms
2. Verify project builds locally on current platform
3. Set up GitHub to run CI/CD workflows
4. Create basic UI for file import
5. Implement legacy file parsing (Sigmund format)
6. Render imported data as text (like original)

### Key Components Being Built
- `/src-tauri/src/analysis/mod.rs` - Analysis data structures
- `/src-tauri/src/transform/mod.rs` - Frequency transformations
- `/src-tauri/src/io/mod.rs` - File import/export
- `/src/App.tsx` - Main React component

---

## Phase 2: Core Visualization

### Goals
- Implement spectral visualization
- Add real-time parameter controls
- Support display mode toggling (frequency/MIDI/note-name)
- Implement logarithmic frequency scaling

### Tasks
1. Build Canvas-based spectrogram renderer
2. Implement partial display with text overlay
3. Add parameter control UI (pivot, add, mult, exp)
4. Implement display mode toggle (spacebar in original)
5. Add timeline/contour visualization
6. Create animated partial rendering

### New Files
- `src/components/Spectrogram.tsx` - Timeline view
- `src/components/PartialDisplay.tsx` - Frequency space rendering
- `src/components/Controls.tsx` - Parameter sliders
- `src/utils/frequency.ts` - Frontend frequency utilities

### Complexity Considerations
- Logarithmic scaling must match original (visual consistency)
- Animation system (Integrator equivalent) for smooth motion
- Real-time updates as user moves cursor/adjusts parameters

---

## Phase 3: Interactivity

### Goals
- Implement partial selection
- Add keyboard shortcuts (original uses many single-key commands)
- Support real-time frequency transformation
- Implement audio playback with current partials

### Tasks
1. Partial selection on click
2. Keyboard shortcuts:
   - `h/H` - Help
   - `s/S` - Toggle sound
   - `SPACE` - Cycle display mode
   - `t/T` - Snap to temperament
   - `p/P` - Set pivot
   - `r/R` - Reset
   - `UP/DOWN` - Change partial count
   - `LEFT/RIGHT` - Navigate frames
   - `x/X` - Export
   - `q/Q/ESC` - Quit

3. Implement CPAL-based audio synthesis
4. Connect UI to Rust backend via Tauri IPC
5. Add help/instructions overlay

### Challenges
- Audio synthesis needs to handle 30+ sine oscillators
- Real-time synthesis must keep up with UI updates
- Phase tracking for smooth synthesis

---

## Phase 4: Import/Export & Polish

### Goals
- Support full legacy file import workflow
- Implement export functionality
- Add session persistence
- Create installer packages

### Tasks
1. Complete Sigmund/SPEAR format parser
2. Support SpIVAC re-import format
3. Add Pure Data format support
4. Implement export functionality
5. Session save/load
6. Cross-platform testing
7. Installer generation
8. Release automation

---

## Mapping: Processing → Rust

### Data Models

**Processing**:
```java
class Parse {
  float[][] freq;
  float[][] amp;
  float[] time;
  float[] contour;
}

class Integrator {
  float value, target;
  void target(float t);
  void update();
}
```

**Rust**:
```rust
pub struct AnalysisFrame {
  pub timestamp_seconds: f32,
  pub partials: Vec<Partial>,
  pub total_energy: f32,
}

pub struct Partial {
  pub frequency_hz: f32,
  pub amplitude: f32,
  pub confidence: f32,
}

// Animation handled in React with requestAnimationFrame
```

### Transformation Functions

**Processing**:
```java
float manipulate(float x) {
  val = x + manipAdd;
  val -= pivot;
  val *= manipMult;
  val = pow(abs(val), manipExp);
  if (val <= 0) val *= -1;
  val += pivot;
  return constrain(val, 0, 20000);
}
```

**Rust** (identical):
```rust
pub fn transform_frequency(freq: f32, pivot: f32, add: f32, mult: f32, exp: f32) -> f32 {
  // Same algorithm, implemented in Rust
}
```

### UI Architecture

**Processing**:
```java
// ControlP5 for UI
// Processing draw loop for rendering
// File drag-and-drop for import
```

**React + Tauri**:
```typescript
// React hooks for state
// Canvas API for rendering
// File input for import
// Tauri invoke for Rust functions
```

---

## Repository Structure After Each Phase

### Phase 1 Complete
```
spivac/
├── src-tauri/
│   ├── Cargo.toml (core deps)
│   ├── src/
│   │   ├── main.rs
│   │   ├── analysis/mod.rs
│   │   ├── transform/mod.rs
│   │   ├── io/mod.rs
│   │   └── audio/mod.rs
│   └── tauri.conf.json
├── src/
│   ├── App.tsx
│   ├── main.tsx
│   └── styles.css
├── package.json
├── vite.config.ts
├── index.html
├── .github/workflows/
│   ├── build.yml
│   └── release.yml
└── docs/
    ├── 01-ARCHITECTURE-ANALYSIS.md
    └── 02-MIGRATION-GUIDE.md
```

### Phase 2 Complete
```
spivac/
├── src/
│   ├── components/
│   │   ├── Spectrogram.tsx
│   │   ├── PartialDisplay.tsx
│   │   └── Controls.tsx
│   ├── utils/
│   │   └── frequency.ts
│   ├── App.tsx
│   └── main.tsx
└── [Phase 1 structure]
```

### Phase 3 Complete
```
spivac/
├── src/
│   ├── state/
│   │   └── analysis.ts
│   ├── components/
│   │   ├── [Phase 2 components]
│   │   └── HelpOverlay.tsx
│   └── [Phase 2 structure]
└── src-tauri/
    ├── src/
    │   ├── audio/playback.rs
    │   └── [Phase 1 modules]
    └── [Phase 1 structure]
```

---

## Code Examples for Each Phase

### Phase 1: Import Legacy File
```rust
// In src-tauri/src/io/mod.rs
#[tauri::command]
pub async fn import_legacy_file(path: String) -> Result<Analysis, String> {
    let lines = fs::read_to_string(path)?
        .lines().collect::<Vec<_>>();
    
    if lines[0].starts_with("SpIVAC:") {
        import_spivac_format(&lines)
    } else {
        import_sigmund_format(&lines)
    }
}
```

### Phase 2: Render Spectrum
```typescript
// In src/components/PartialDisplay.tsx
export const PartialDisplay: React.FC<Props> = ({ frame, params }) => {
  return (
    <canvas
      ref={canvasRef}
      onRender={() => {
        const ctx = canvasRef.current?.getContext('2d')!;
        frame.partials.forEach((partial, i) => {
          const transformed = transformFrequency(
            partial.frequency_hz,
            params.pivot,
            params.add,
            params.mult,
            params.exp
          );
          const y = frequencyToY(transformed);
          ctx.fillText(partial.frequency_hz.toFixed(0), 0, y);
        });
      }}
    />
  );
};
```

### Phase 3: Audio Playback
```rust
// In src-tauri/src/audio/playback.rs
pub struct OscillatorBank {
    oscillators: Vec<SineOscillator>,
    sample_rate: u32,
}

impl OscillatorBank {
    pub fn set_frequencies_and_gains(&mut self, f_and_a: &[(f32, f32)]) {
        for (osc, (freq, gain)) in self.oscillators.iter_mut().zip(f_and_a) {
            osc.set_frequency(*freq);
            osc.set_gain(*gain);
        }
    }
    
    pub fn process(&mut self) -> f32 {
        self.oscillators.iter_mut().map(|o| o.next()).sum()
    }
}
```

### Phase 4: Export Analysis
```typescript
// In src/App.tsx
async function exportFrame() {
    const result = await invoke('export_analysis', {
        analysisData: transformedFrames,
        outputPath: '/path/to/export.txt',
    });
    console.log(result);
}
```

---

## Risks & Mitigation

### Risk: Performance with Large Analyses
**Mitigation**: 
- Render only visible partials
- Use WebGL for canvas if needed
- Implement partial culling in Rust

### Risk: Audio Latency
**Mitigation**:
- Use native CPAL, not web audio
- Pre-calculate synthesis buffers
- Profile with criterion benchmarks

### Risk: Cross-Platform File Dialogs
**Mitigation**:
- Use Tauri's `open_file_dialog` API
- Test on all three platforms early

### Risk: FFT Library Integration
**Mitigation**:
- aubio-sys is available as fallback FFI
- Start with simple peak-picking if needed
- Build custom analyzer if libraries fail

---

## Recommended Dev Workflow

1. **Daily builds**: Run `npm run dev` to verify compiles
2. **Testing**: `cargo test --manifest-path src-tauri/Cargo.toml`
3. **Local build**: `npm run build` before PR
4. **Git workflow**: Commit to feature branches, test on CI before merge
5. **Version bumps**: Update version in `src-tauri/Cargo.toml`, `package.json`, and tag release
