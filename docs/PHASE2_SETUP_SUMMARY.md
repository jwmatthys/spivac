# SPIVAC Phase 2 Setup Summary

> **Historical summary:** FFTW, aubio, confidence-scoring, and timeline
> recommendations below are superseded. See the
> [current Phase 2 architecture](PHASE2_ARCHITECTURE_REVISION.md), which
> retains Hungarian tracking alongside rustfft.

## What We've Created

Over the past analysis, we've created 4 comprehensive documents that form the complete blueprint for Phase 2 development:

### Document Overview

| Document | Purpose | Key Sections | Read Time |
|----------|---------|--------------|-----------|
| **DOMAIN_MODEL.md** | Define data structures | 10 core abstractions, relationships, future capabilities | 30 min |
| **ANALYSIS_PIPELINE.md** | Explain processing flow | 6 stages, algorithms, debugging, pluggable engines | 25 min |
| **ANALYSIS_ENGINE_DECISION.md** | Justify aubio+Hungarian | Sigmund~ analysis, aubio comparison, implementation plan | 20 min |
| **PHASE2_QUICK_REFERENCE.md** | Navigation guide | Documents, decisions, checklist, gotchas | 15 min |
| **PHASE2_IMPLEMENTATION_ROADMAP.md** | Build tasks | 9 steps with code skeletons, testing strategy | 30 min |

**Total reading time: ~2 hours** (then implementation begins)

---

## Architecture Decisions Made (For Your Approval)

### 1. Analysis Engine: aubio + Hungarian Tracking

✅ **Decision**: Use aubio for peak detection + custom Hungarian algorithm for tracking

**Rationale**:
- aubio is production-tested (used in Sonic Pi, SuperCollider, etc.)
- Maintains Sigmund~'s accuracy in musical range (<2kHz)
- Provides phase information (Sigmund~ doesn't)
- Noise-robust adaptive thresholding
- Hungarian tracking (optimal assignment) is superior to Sigmund's greedy approach

**Future option**: Add Sigmund~ masking refinement in Phase 3 if sub-2kHz accuracy insufficient

---

### 2. FFT Backend: FFTW (with rustfft fallback)

✅ **Decision**: Primary: FFTW via fftw-sys. Fallback: rustfft (pure Rust)

**Rationale**:
- FFTW is fastest and most compatible across platforms
- fftw-sys provides safe Rust bindings
- rustfft available if linking issues arise (slower but no C dependency)

**Installation**:
```bash
# macOS: brew install fftw
# Linux: sudo apt-get install libfftw3-dev
# Windows: vcpkg install fftw3:x64-windows
```

---

### 3. Data Model: Domain-First Design

✅ **Decision**: Design all structures around musical capabilities first, algorithm compatibility second

**10 Core Abstractions**:
1. **AudioSource** - Input audio file
2. **Analysis** - Immutable result of spectral analysis
3. **Partial** - Single harmonic with optional tracking
4. **SpectralFrame** - Analysis snapshot at one moment
5. **SpectralRegion** - Named, persistent groupings of partials
6. **PitchRepresentation** - Unified frequency storage with multiple display lenses
7. **Transformation** - Composable, reversible musical operations
8. **Selection** - Temporary user selection (independent from regions)
9. **Session** - Workspace containing all data and state
10. **UndoableCommand** - Reversible operations for undo/redo

**All justified from compositional perspective**, not legacy compatibility.

---

### 4. Pipeline Architecture: 6 Modular Stages

✅ **Decision**: Clear separation between processing stages, with pluggable backends

**6 Stages**:
1. Windowing (overlapping frames with spectral window)
2. FFT Analysis (frequency domain transformation)
3. Peak Picking (find candidate partials)
4. Partial Tracking (connect peaks across time)
5. Confidence Scoring (assess reliability)
6. Normalization (convert to domain model)

**Benefit**: Each stage can be replaced independently (e.g., swap peak picking algorithm without touching tracking)

---

### 5. Implementation Strategy: 4-Week Phased Approach

✅ **Decision**: Build in 4 weekly phases with clear milestones

- **Week 1**: Core structures + FFT pipeline (domain.rs, loader.rs, fft.rs)
- **Week 2**: Analysis algorithms (peaks.rs, tracking.rs, confidence.rs)
- **Week 3**: Integration + UI (pipeline.rs, Tauri IPC, React components)
- **Week 4**: Testing + refinement (unit/integration tests, performance)

**Success criteria**: Load audio → analyze → visualize in <5 seconds

---

## Key Design Principles (For Reference)

### Immutability
- **Analysis** objects are immutable and cacheable
- Transformations create new objects, never modify originals
- Enables A/B comparison and re-analysis without losing edits

### Separation of Concerns
- **DSP Layer**: Windowing, FFT, peak detection (algorithms)
- **Domain Layer**: Partial, Analysis, Transformation (data model)
- **UI Layer**: React components that query domain (visualization)
- Each layer is independent, testable, replaceable

### Composability
- Transformations can be chained (transpose then scale then...)
- Operations can be undone/redone
- Regions can use boolean operations (union, intersection, etc.)

### Musical Flexibility
- PitchRepresentation stores Hz but displays as MIDI/notes/ratios/cents
- Partial tracking enables gestural synthesis
- Phase information enables spectral morphing
- Confidence scores guide automatic decisions

---

## Questions for You (Before Week 1 Implementation)

Before we start coding Phase 2, I need clarity on a few musical/UX decisions:

### Question 1: Partial Visualization

When viewing a spectrogram, should we show:
- **A)** Each partial as a vertical line (frequency × amplitude)
- **B)** A filled spectrogram (time × frequency heatmap)
- **C)** Both (toggle between views)

**Impact**: Affects how we render SpectralFrame in React

### Question 2: Real-Time vs Offline

For Phase 2, should analysis support:
- **A)** Only offline (load file, analyze complete file, then view)
- **B)** Real-time streaming (analyze live input or long files progressively)
- **C)** Both (more complex but future-proof)

**Impact**: Affects pipeline architecture (caching, progress callbacks)

### Question 3: Partial Filtering

When displaying partials, should users be able to:
- **A)** Filter by confidence (hide low-confidence peaks)
- **B)** Filter by frequency range (e.g., show only 100-2000 Hz)
- **C)** Both
- **D)** Filter by number (show top N partials by amplitude)

**Impact**: Affects PartialFilter design and UI controls

### Question 4: First Musical Use Case

What's the first compositional workflow you want to test?
- **A)** Load harmonic audio (violin) → see clean partial detection
- **B)** Load complex audio (speech/noise) → see robustness
- **C)** Compare different window functions → understand tradeoffs
- **D)** Edit partials and hear the result

**Impact**: Guides test audio selection and UI priority

### Question 5: Undo/Redo Scope

Should undo/redo cover:
- **A)** Only UI actions (parameter changes, selections)
- **B)** Only data transformations (frequency edits)
- **C)** Everything (including which audio file is loaded)

**Impact**: Affects how we design UndoableCommand capture

---

## Remaining Open Questions (For Phase 3+)

These don't block Phase 2 but are good to think about:

1. **Should we implement Sigmund~ masking in Phase 3?**
   - Current plan: aubio-only for Phase 2, add Sigmund if testing shows need
   - Your feedback on ANALYSIS_ENGINE_DECISION.md?

2. **Should partial tracking store vibrato/onset/decay?**
   - Current model: Partial stores optional vibrato, onset, decay
   - Realistic to detect in Phase 2?

3. **Should we support multiple analyses per AudioSource?**
   - Current design: Yes (Analysis has source_id reference)
   - Use case: Different FFT sizes for same audio?

4. **For export, what format should we support first?**
   - SPEAR format (compatible with original tools)?
   - Custom JSON (easy to serialize)?
   - Both?

---

## Files Created

```
docs/
├── DOMAIN_MODEL.md                  (22KB) ★ Core
├── ANALYSIS_PIPELINE.md             (19KB) ★ Core
├── ANALYSIS_ENGINE_DECISION.md      (14KB) ★ Core
├── PHASE2_IMPLEMENTATION_ROADMAP.md (15KB) ★ Core
├── PHASE2_QUICK_REFERENCE.md        (10KB) Navigation
│
└── [Existing files]
    ├── 01-ARCHITECTURE-ANALYSIS.md  (Legacy reference)
    ├── 03-DEVELOPMENT-GUIDE.md      (Needs update for Phase 2)
    └── ...
```

---

## Next Actions

### Before Week 1 Code Work

1. ✅ Read the 4 core documents (2 hours)
2. ✅ Answer the 5 questions above
3. ✅ Verify FFTW can be installed on dev machine
4. ✅ Create Git branch for Phase 2 (`feature/phase-2-analysis`)

### During Week 1 (Ready to Start)

We can begin implementing:
- Domain model structures (Partial, SpectralFrame, Analysis)
- Audio loader (WAV file support)
- Windowing + FFT pipeline
- Unit tests for each module

---

## Success Metrics

By end of Week 1, we should have:
- ✅ All domain structures working (serde serialization tested)
- ✅ WAV files loading successfully
- ✅ FFT producing correct results (verified with synthetic sine)
- ✅ Windowing generating correct number of frames
- ✅ 50+ unit tests passing

By end of Week 2, we should have:
- ✅ Peaks detected on real audio
- ✅ Partials tracked smoothly across frames
- ✅ Confidence scores in reasonable range
- ✅ 100+ unit tests passing
- ✅ Integration tests on 1-second test file

By end of Week 3, we should have:
- ✅ Full pipeline working
- ✅ Tauri commands callable from React
- ✅ Spectrogram displaying in browser
- ✅ Performance <5 seconds for 10-second audio
- ✅ All 3 platforms building

By end of Week 4, we should have:
- ✅ 150+ tests passing
- ✅ Performance optimized
- ✅ Documentation updated
- ✅ Ready for user testing

---

## Confidence Level

I'm **very confident** in this architecture because:

1. **Domain model is derived from musical capabilities**, not forced compatibility
2. **Sigmund~ thoroughly analyzed** (parabolic interpolation + masking understood)
3. **aubio is production-proven** (used in real audio software)
4. **Hungarian tracking is well-established** algorithm
5. **Separation of concerns is clean** (DSP/Domain/UI decoupled)
6. **Implementation steps are concrete** with code examples
7. **Testing strategy is comprehensive** (unit/integration/E2E)
8. **Performance targets are achievable** with FFTW backend

Risk factors are **low**:
- FFI safety (contained in one module)
- FFTW linking (fallback to rustfft exists)
- Performance (5-second target is conservative)

---

Generated: January 2026

Ready to begin Phase 2 implementation upon your approval and answers to the 5 questions above.
