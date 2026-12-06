# SPIVAC Phase 2: Complete Architecture & Implementation Plan

> **Historical launch summary:** The backend and schedule below are
> superseded. See the [current Phase 2 architecture](docs/PHASE2_ARCHITECTURE_REVISION.md)
> for rustfft, Hungarian tracking, and the revised schedule.

## 🎯 Mission

Transform SPIVAC from a legacy Processing/Pure Data proof-of-concept into a modern, cross-platform spectral composition environment with internal audio analysis.

**Timeline**: 4 weeks (Phase 2.1 → 2.2 → 2.3 → 2.4)
**Outcome**: Working "load audio → analyze → visualize spectrogram" application

---

## 📚 Complete Documentation (116KB, 3600 lines)

### 7 Core Documents Created

1. **[DOMAIN_MODEL.md](docs/DOMAIN_MODEL.md)** (24KB)
   - 10 core abstractions designed from first principles
   - Musical capabilities drive architecture
   - Relationships and example usage

2. **[ANALYSIS_PIPELINE.md](docs/ANALYSIS_PIPELINE.md)** (24KB)
   - 6 modular processing stages
   - Detailed algorithms with pseudocode
   - Pluggable backends (aubio, Sigmund~, custom)

3. **[ANALYSIS_ENGINE_DECISION.md](docs/ANALYSIS_ENGINE_DECISION.md)** (16KB)
   - Deep analysis of sigmund~.c source code
   - Comparison matrix: aubio vs Sigmund~ vs custom
   - Implementation strategy for 3 phases

4. **[PHASE2_FINAL_DECISIONS.md](docs/PHASE2_FINAL_DECISIONS.md)** (12KB)
   - Spectrogram visualization specs (viridis heatmap, log-frequency)
   - Partial filtering UI (frequency range + top N)
   - Real speech as first test case

5. **[PHASE2_IMPLEMENTATION_ROADMAP.md](docs/PHASE2_IMPLEMENTATION_ROADMAP.md)** (16KB)
   - 9 implementation steps with code skeletons
   - Tauri IPC commands and React components
   - Testing strategy (unit → integration → E2E)

6. **[PHASE2_QUICK_REFERENCE.md](docs/PHASE2_QUICK_REFERENCE.md)** (12KB)
   - Architecture diagram
   - Key decisions summary
   - Common gotchas and solutions
   - Performance targets

7. **[PHASE2_INDEX.md](docs/PHASE2_INDEX.md)** (12KB)
   - Reading order and cross-references
   - Quick links for all topics
   - Implementation checklist

---

## 🏗️ Architecture at a Glance

```
React Frontend (TypeScript)
  ↓ Tauri IPC
Rust Backend (Analysis Engine)
  ├─ Audio I/O (hound WAV loader)
  ├─ Processing Pipeline
  │  ├─ Windowing (Hann window)
  │  ├─ FFT (FFTW backend)
  │  ├─ Peak Detection (local maxima + parabolic interpolation)
  │  ├─ Partial Tracking (Hungarian algorithm)
  │  └─ Build SpectralFrame
  └─ Domain Model (Partial, Analysis, Session)
  ↓
Visualization (Viridis heatmap, log-frequency axis)
```

---

## 🎼 Core Data Model (10 Abstractions)

```rust
// Analysis Input
pub struct AudioSource {
    pub id: SourceId,
    pub file_path: PathBuf,
    pub sample_rate: u32,
    pub duration: f32,
}

// Analysis Output
pub struct Analysis {
    pub id: AnalysisId,
    pub source_id: SourceId,
    pub frames: Vec<SpectralFrame>,  // Time × frequency data
    pub parameters: AnalysisParameters,
}

// Spectral Data
pub struct SpectralFrame {
    pub timestamp_seconds: f32,
    pub partials: Vec<Partial>,      // 5-50 per frame
}

pub struct Partial {
    pub frequency_hz: f32,
    pub amplitude: f32,              // 0-1 linear
    pub phase_radians: Option<f32>,
    pub track_id: Option<TrackId>,   // Follow across frames
    pub confidence: f32,              // 0-1 (always 1.0 in Phase 2)
}

// Compositional Operations
pub struct Transformation {
    pub id: TransformationId,
    pub analysis_id: AnalysisId,
    pub operations: Vec<TransformOperation>,
    pub target_regions: Vec<RegionId>,
}

pub enum TransformOperation {
    Transpose { semitones: f32 },
    Scale { factor: f32 },
    Shift { hz: f32 },
    Delete,
    // ... more
}

// Session Workspace
pub struct Session {
    pub id: SessionId,
    pub sources: Vec<AudioSource>,
    pub analyses: Vec<Analysis>,
    pub transformations: Vec<Transformation>,
    pub regions: Vec<SpectralRegion>,
    pub history: Vec<UndoableCommand>,
}
```

---

## 🔄 Analysis Pipeline: 6 Stages

```
1. WINDOWING
   Input:  Raw PCM audio
   Output: WindowedFrame[]
   
2. FFT ANALYSIS
   Input:  WindowedFrame[]
   Output: ComplexSpectrum[] (magnitude + phase)
   
3. PEAK PICKING
   Input:  ComplexSpectrum[]
   Output: PeakCandidate[] (local maxima)
   
4. PARTIAL TRACKING
   Input:  PeakCandidate[] per frame
   Output: PartialTrack[] (linked across frames)
   
5. CONFIDENCE SCORING
   Input:  PartialTrack[]
   Output: ConfidenceMetrics (Phase 3+, skipped Phase 2)
   
6. NORMALIZATION
   Input:  PartialTrack[], PeakCandidate[]
   Output: SpectralFrame[]  ← Ready for domain model
```

---

## 🎯 Key Design Decisions

| Decision | Rationale |
|----------|-----------|
| **Domain-first design** | Musical capabilities drive architecture |
| **aubio analysis (Phase 3)** | Production-tested, start simple in Phase 2 |
| **Hungarian tracking** | Optimal partial assignment, enables composition |
| **Viridis spectrogram** | Perceptually uniform, colorblind-friendly |
| **Log-frequency axis** | Humans perceive pitch logarithmically |
| **No confidence scoring (Phase 2)** | User feedback: not useful, deferred to Phase 4+ |
| **Real speech test case** | Tests robustness on complex inharmonic content |
| **FFTW backend** | Fastest FFT, well-supported on 3 platforms |

---

## 📅 4-Week Implementation Plan

### Week 1: Foundation
- **Steps 1-4**: Domain structures, audio loader, windowing, FFT
- **Deliverables**: Domain model working, WAV files loading
- **Testing**: 50+ unit tests

### Week 2: Algorithms  
- **Steps 5-7**: Peak detection, Hungarian tracking, pipeline
- **Deliverables**: Peaks detected, partials tracked
- **Testing**: 100+ tests, real audio integration

### Week 3: Integration + UI
- **Steps 8-9**: Tauri IPC, React visualization
- **Deliverables**: Spectrogram renders in browser
- **Testing**: E2E on real audio

### Week 4: Polish
- **Performance optimization, cross-platform testing**
- **Deliverables**: <5 second analysis, all 3 platforms building
- **Testing**: 150+ tests, ready for user feedback

---

## 📊 Spectrogram Visualization

### Visual Encoding
- **Canvas**: 800px × 400px
- **X-axis**: Time (linear, seconds)
- **Y-axis**: Frequency (log scale, 20-20000 Hz)
- **Color**: Viridis (amplitude → brightness)

### Interactive Features
- Timeline scrubber (jump to frame)
- Frequency range slider (20-20000 Hz)
- Top N partials spinner (1-100)
- Zoom in/out

### Why Log-Frequency
- Equal spacing on screen = equal musical intervals
- 100-200 Hz gets same screen space as 1-2 kHz
- Perceptually matches human hearing

---

## 🧪 Testing Strategy

### Unit Tests (50+)
- Domain serialization
- Windowing correctness  
- FFT round-trip accuracy
- Peak finding on synthetic signals
- Hungarian cost matrix

### Integration Tests (10+)
- Full pipeline on 1-second test file
- Real speech analysis
- Performance verification

### E2E Tests (3+)
- Load → analyze → visualize workflow
- Cross-platform build verification

---

## 📈 Performance Targets

| Task | Target | Measurement |
|------|--------|-------------|
| Load 10s WAV | <500ms | File I/O |
| Windowing | <100ms | Frame generation |
| FFT | ~200ms | FFTW cost |
| Peak Picking | ~50ms | Per-frame |
| Tracking | ~100ms | Hungarian O(n³) |
| Total Pipeline | **<5s** | Full 10s audio |
| Spectrogram Render | 60 FPS | Canvas rendering |

---

## ✅ Success Criteria

### End of Week 1
- ✅ All domain structures working
- ✅ WAV files loading successfully
- ✅ FFT producing expected results
- ✅ 50+ unit tests passing

### End of Week 2
- ✅ Peaks detected on real speech audio
- ✅ Partials tracked across frames
- ✅ Integration tests passing
- ✅ 100+ tests total

### End of Week 3
- ✅ Full pipeline working
- ✅ Spectrogram renders in React
- ✅ <5 second analysis time
- ✅ All 3 platforms building

### End of Week 4
- ✅ 150+ tests passing
- ✅ Performance optimized
- ✅ Ready for user testing

---

## 🚀 Ready to Start

### Pre-Implementation Checklist

- [x] Domain model designed and justified
- [x] Analysis pipeline documented
- [x] Algorithm analysis completed (sigmund~.c)
- [x] UI/UX decisions finalized
- [x] Implementation steps detailed with code skeletons
- [x] Testing strategy defined
- [x] Cross-platform build strategy confirmed

### Next Steps

1. **Review Documents** (2 hours)
   - Read all 7 documents in order
   - Ask clarifying questions
   
2. **Environment Setup** (1-2 hours)
   - Verify FFTW installation capability
   - Confirm Tauri project builds
   - Create Git branch: `feature/phase-2-analysis`

3. **Begin Week 1** (Start date: TBD)
   - Implement Steps 1-4
   - Write domain structures
   - Set up test infrastructure

---

## 📚 Documentation Organization

```
docs/
├── PHASE2_INDEX.md              ← Start here (navigation guide)
├── DOMAIN_MODEL.md              (25KB, core abstractions)
├── ANALYSIS_PIPELINE.md         (24KB, processing stages)
├── ANALYSIS_ENGINE_DECISION.md  (16KB, algorithm justification)
├── PHASE2_FINAL_DECISIONS.md    (12KB, UI/UX specs)
├── PHASE2_IMPLEMENTATION_ROADMAP.md (16KB, build tasks)
├── PHASE2_QUICK_REFERENCE.md    (12KB, quick lookup)
│
└── [Phase 1 Reference]
    ├── 01-ARCHITECTURE-ANALYSIS.md  (legacy)
    ├── 03-DEVELOPMENT-GUIDE.md      (needs Phase 2 update)
    └── ...
```

---

## 🎓 Key Insights

### Why This Architecture Works

1. **Domain Model Scales**
   - 10 abstractions cover all future compositional workflows
   - Separation of Analysis (immutable) from Transformation (mutable)
   - Partial tracking enables gestural synthesis
   - Region boolean operations enable complex workflows

2. **Pipeline is Pluggable**
   - Each stage can be replaced independently
   - Start simple, upgrade based on testing
   - aubio integration seamless in Phase 3

3. **Testing is Straightforward**
   - Each module testable in isolation
   - Synthetic test cases for validation
   - Real speech for robustness testing

---

## 🔮 Future Extensions (Phases 3+)

### Phase 3: Mature Analysis
- aubio integration for better peak detection
- Vibrato and onset detection
- Sigmund~ masking refinement (if needed)

### Phase 4: Transformation Engine  
- Full undo/redo system
- Composable operations
- Real-time playback with visualization

### Phase 5: Advanced UI
- Region editing and manipulation
- Comparison view (original vs transformed)
- Note name display and tuning control

### Phase 6+: Long-term
- ML-based partial detection
- Real-time streaming analysis
- Export to standard formats (SPEAR, etc.)

---

## 📞 Questions?

Refer to [PHASE2_INDEX.md](docs/PHASE2_INDEX.md) for quick links to any topic.

Each document is self-contained and can be read independently.

---

**Status**: ✅ Ready for Phase 2 implementation

**Last Updated**: January 2026

**Author**: Analysis & Planning (Copilot)
