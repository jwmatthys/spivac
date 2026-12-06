# SPIVAC Phase 2 Quick Reference

> **Historical reference:** Its FFTW, aubio, confidence-scoring, and timeline
> guidance is superseded. Use the
> [current Phase 2 architecture and schedule](PHASE2_ARCHITECTURE_REVISION.md):
> rustfft and Hungarian tracking are Phase 2 requirements.

## Documents Overview

You now have 4 key documents that work together:

### 1. **DOMAIN_MODEL.md** ← Start here
- Defines the **data model** (Partial, Analysis, Transformation, etc.)
- Explains **why each structure exists** (musical capabilities)
- Shows **relationships and usage patterns**
- Justified from first principles, not legacy compatibility

### 2. **ANALYSIS_PIPELINE.md** ← Understand the flow
- Explains **how audio becomes Analysis** (6 processing stages)
- Details **each pipeline stage** with code examples
- Shows **pluggable analysis engines** (aubio, Sigmund, custom)
- Describes **debugging and validation** strategies

### 3. **ANALYSIS_ENGINE_DECISION.md** ← Learn the choice
- Compares **aubio vs Sigmund~** vs custom approaches
- Shows **detailed code analysis** of sigmund~.c
- Explains **sub-2kHz optimization** strategies
- Gives **implementation plan** (Phase 2.1 → Phase 2.2 → Phase 3)

### 4. **PHASE2_IMPLEMENTATION_ROADMAP.md** ← Build it
- Lists **9 concrete implementation steps** (Step 1-9)
- Provides **code skeletons** for each module
- Shows **Tauri IPC commands** and React components
- Includes **testing strategy** and success criteria

---

## Quick Start Checklist

### Understanding Phase (1-2 hours)

- [ ] Read DOMAIN_MODEL.md (20 min) → understand data structures
- [ ] Read ANALYSIS_PIPELINE.md (20 min) → understand flow
- [ ] Read ANALYSIS_ENGINE_DECISION.md (20 min) → understand why aubio
- [ ] Skim PHASE2_IMPLEMENTATION_ROADMAP.md (5 min) → understand tasks

### Environment Setup (1-2 hours)

- [ ] Review Cargo.toml dependencies in Phase2 roadmap
- [ ] Check if FFTW can be installed on dev machine
  ```bash
  # macOS
  brew install fftw
  
  # Ubuntu/Debian
  sudo apt-get install libfftw3-dev
  
  # Windows: Use vcpkg
  vcpkg install fftw3:x64-windows
  ```
- [ ] Verify existing Tauri project structure
- [ ] Confirm React build working

### Implementation Phases

**Phase 2.1** (Week 1): Core structures + FFT pipeline
- Domain model structures (domain.rs)
- Audio loading (loader.rs)
- Windowing + FFT (windowing.rs, fft.rs)

**Phase 2.2** (Week 2): Analysis algorithms
- Peak detection (peaks.rs)
- Partial tracking (tracking.rs)
- Confidence scoring (confidence.rs)

**Phase 2.3** (Week 3): Integration + UI
- Pipeline orchestration (pipeline.rs)
- Tauri IPC commands (main.rs)
- React visualization (AnalysisView.tsx)

**Phase 2.4** (Week 4): Testing + refinement
- Unit tests for all modules
- Integration tests
- Performance optimization

---

## Architecture Diagram

```
┌─────────────────────────────────────────────────────┐
│                    SPIVAC Phase 2                    │
│         Spectral Composition Environment            │
└─────────────────────────────────────────────────────┘

┌─ React Frontend ────────────────────────────────────┐
│                                                     │
│  AnalysisView                                       │
│  ├── Load Audio Button                              │
│  ├── Spectrogram Visualization                      │
│  │   └── SpectrogramDisplay (SVG)                   │
│  ├── Partial List / Details Panel                   │
│  └── Timeline Scrubber                              │
│                                                     │
└─────────────────────────────────────────────────────┘
              ↓ Tauri IPC
┌─ Tauri Backend (Rust) ──────────────────────────────┐
│                                                     │
│  Commands (main.rs)                                 │
│  ├── analyze_audio()                                │
│  ├── get_analysis()                                 │
│  └── transform_analysis()                           │
│                                                     │
│  Domain Model (analysis/domain.rs)                  │
│  ├── Partial                                        │
│  ├── SpectralFrame                                  │
│  ├── Analysis                                       │
│  └── Types (SourceId, AnalysisId, etc.)             │
│                                                     │
│  Analysis Pipeline (analysis/pipeline.rs)           │
│  ├── 1. Load Audio                                  │
│  ├── 2. Apply Windowing                             │
│  ├── 3. Compute FFT                                 │
│  ├── 4. Pick Peaks                                  │
│  ├── 5. Track Partials                              │
│  └── 6. Score Confidence                            │
│                                                     │
│  Algorithms (analysis/*.rs)                         │
│  ├── windowing.rs → WindowedFrame[]                 │
│  ├── fft.rs → ComplexSpectrum[]  [FFTW FFI]         │
│  ├── peaks.rs → PeakCandidate[]  [Local max finding]│
│  ├── tracking.rs → PartialTrack[] [Hungarian alg]   │
│  └── confidence.rs → ConfidenceMetrics              │
│                                                     │
│  Audio I/O (audio/*.rs)                             │
│  └── loader.rs → AudioData [hound WAV loader]       │
│                                                     │
└─────────────────────────────────────────────────────┘

Legend:
  [X] = External dependency
  → = Data transformation
  ├─ = Component or module
```

---

## Key Decisions Made

| Decision | Rationale |
|----------|-----------|
| **Domain Model First** | Defines capabilities before code, ensures architecture matches needs |
| **aubio Peak Detection** | Production-tested, noise-robust, maintains Sigmund~ accuracy |
| **Hungarian Tracking** | Optimal partial assignment, enables compositional workflows |
| **FFTW Backend** | Fastest FFT, well-supported on 3 platforms |
| **React Frontend** | Type-safe, component-reusable, familiar to web developers |
| **Tauri IPC** | Minimal overhead, decoupled back/front, easy to extend |
| **UUIDs for IDs** | Globally unique, can serialize/persist easily |

---

## Common Gotchas & Solutions

### Linking FFTW

**Problem**: FFTW not found on Windows

**Solution**: 
```toml
# Cargo.toml
[dependencies.fftw]
version = "0.13"
features = ["from_path"]  # Let user specify path

# Then at build time:
# Windows: use vcpkg
# or use rustfft as fallback
```

### FFI Safety

**Problem**: Unsafe Rust code in FFT wrapper

**Solution**:
- Keep all FFTW calls in single module (fft.rs)
- Wrap in Result<> with proper error handling
- Document safety invariants
- Add tests that verify correctness

### Phase Unwrapping

**Problem**: Phase discontinuities at ±π

**Solution**:
- Store phase but don't require it for MVP
- Use magnitude-only peak picking initially
- Add phase tracking in Phase 3 (optional)

### Hungarian Algorithm Performance

**Problem**: O(n³) algorithm with 100 peaks?

**Solution**:
- 100 peaks → 1,000,000 operations (fine, <1ms)
- If peak count exceeds 100, pre-filter to top 50 by amplitude
- Profiling will show if it's actually slow

### Serialization Issues

**Problem**: Tauri message size limits

**Solution**:
- Send frame-by-frame (paginate large analyses)
- Compress before sending (protobuf or msgpack)
- Cache on backend, send frame indices

---

## Testing Pyramid

```
              /\         E2E Tests
             /  \        (Full audio → visualization)
            /────\       1-2 tests
           /      \
          /        \     Integration Tests
         /──────────\    (Pipeline complete)
        /            \   5-10 tests
       /              \
      /────────────────\ Unit Tests
     /                  \ (Each module isolated)
    /                    \ 50+ tests
   /                      \
```

**Unit Tests** (Fastest, Most Coverage):
- Peak finding on synthetic sine
- Hungarian cost matrix
- Confidence scorer edge cases
- Domain serialization

**Integration Tests** (Medium):
- Full pipeline on 1-second test file
- Verify frame count matches
- Check partial continuity

**E2E Tests** (Slowest, Real):
- Load real violin recording
- Analyze (measure time)
- Verify spectrogram looks right

---

## Performance Targets

| Task | Target | Measurement |
|------|--------|-------------|
| Load 10s WAV | <500ms | File I/O + parsing |
| Windowing | <100ms | Frame generation |
| FFT (2048 bins) | ~200ms | FFTW cost |
| Peak Picking | ~50ms | Per-frame |
| Hungarian Track | ~100ms | O(n³) algorithm |
| Confidence Score | ~50ms | Per-frame metrics |
| **Total** | **<5s** | Full pipeline |

If slower, profile with perf / flamegraph and optimize:
- Parallelize FFT with rayon
- Reduce peak count before tracking
- Use SIMD where possible

---

## Documentation Map

```
docs/
├── 00-README.md                    (Project overview)
├── 01-ARCHITECTURE-ANALYSIS.md     (Legacy architecture - reference)
├── DOMAIN_MODEL.md                 (★ Core data model)
├── ANALYSIS_PIPELINE.md            (★ Processing stages)
├── ANALYSIS_ENGINE_DECISION.md     (★ Why aubio+Hungarian)
├── PHASE2_IMPLEMENTATION_ROADMAP.md (★ Build tasks)
│
├── DEVELOPMENT_GUIDE.md            (Existing, may need update)
├── MODERNIZATION_SUMMARY.md        (Phase 1 summary)
└── ...
```

**★ = Essential for Phase 2**

---

## Next Steps

### Immediate (Today/Tomorrow)
1. Review all 4 documents (3 hours)
2. Verify FFTW can be installed on dev machine
3. Create Git branch for Phase 2
4. Set up module structure

### Week 1
1. Implement domain.rs (Partial, SpectralFrame, Analysis)
2. Implement audio/loader.rs (WAV loading)
3. Implement windowing.rs (frames)
4. Implement fft.rs (FFTW wrapper)
5. Add unit tests

### Week 2
1. Implement peaks.rs (peak detection)
2. Implement tracking.rs (Hungarian algorithm)
3. Implement confidence.rs (scoring)
4. Add integration tests

### Week 3
1. Implement pipeline.rs (orchestration)
2. Add Tauri commands (main.rs)
3. Build React components (AnalysisView.tsx)

### Week 4
1. Performance optimization
2. Cross-platform build testing
3. Documentation + examples

---

Generated: January 2026
