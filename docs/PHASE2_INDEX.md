# SPIVAC Phase 2: Complete Documentation Index

> **Historical index:** Some linked documents describe superseded plans. Start
> with [musical operations](MUSICAL_OPERATIONS.md) and the
> [current architecture and Phase 2 schedule](PHASE2_ARCHITECTURE_REVISION.md).
> The current plan uses rustfft and Hungarian tracking, not FFTW or aubio.

## Overview

Phase 2 transforms SPIVAC from a proof-of-concept into a working spectral composition environment with internal audio analysis. This index guides you through 6 comprehensive documents that cover architecture, algorithms, design decisions, and implementation.

---

## Reading Order

### For Quick Overview (30 minutes)
1. **PHASE2_QUICK_REFERENCE.md** ← Start here if short on time
   - 1-page architecture diagram
   - Quick decision summary
   - Common gotchas and solutions
   - Next steps checklist

### For Complete Understanding (2-3 hours)

**Foundation (understand what we're building)**:
1. **DOMAIN_MODEL.md** (22KB, 30 min)
   - 10 core abstractions (Partial, Analysis, Transformation, etc.)
   - Why each structure exists (musical capabilities)
   - Relationships and example usage
   - Future compositional capabilities enabled

2. **ANALYSIS_PIPELINE.md** (19KB, 25 min)
   - How audio becomes Analysis (6 processing stages)
   - Each stage with algorithm explanation
   - Pluggable analysis engines (aubio, Sigmund~, custom)
   - Debugging and validation strategies

**Decision Rationale (why we chose these approaches)**:
3. **ANALYSIS_ENGINE_DECISION.md** (14KB, 20 min)
   - Detailed analysis of sigmund~.c source code
   - Comparison: aubio vs Sigmund~ vs custom
   - Why aubio + Hungarian tracking is optimal
   - Implementation strategy (Phase 2 → Phase 3 → Phase 4)

**Musical Workflow & UI (what users will interact with)**:
4. **PHASE2_FINAL_DECISIONS.md** (11KB, 15 min)
   - Spectrogram visualization (viridis heatmap, log-frequency)
   - Partial filtering (frequency range + top N)
   - Real speech as first test case
   - Performance requirements and implementation notes

**Implementation Blueprint (how to build it)**:
5. **PHASE2_IMPLEMENTATION_ROADMAP.md** (15KB, 30 min)
   - 9 concrete implementation steps
   - Code skeletons for each module
   - Tauri IPC commands and React components
   - Testing strategy (unit → integration → E2E)

**Navigation & Checklist (keep handy while coding)**:
6. **PHASE2_QUICK_REFERENCE.md** (10KB, 15 min)
   - Architecture diagram
   - Decision matrix
   - Gotchas and solutions
   - Performance targets
   - Testing pyramid

---

## Document Purposes

| Document | Purpose | For Whom | Length | Time |
|----------|---------|----------|--------|------|
| DOMAIN_MODEL.md | Define data structures | Architects | 22KB | 30m |
| ANALYSIS_PIPELINE.md | Explain processing flow | DSP developers | 19KB | 25m |
| ANALYSIS_ENGINE_DECISION.md | Justify aubio + Hungarian | Tech leads | 14KB | 20m |
| PHASE2_FINAL_DECISIONS.md | Musical workflow + UI | Product/UX | 11KB | 15m |
| PHASE2_IMPLEMENTATION_ROADMAP.md | Build tasks | All developers | 15KB | 30m |
| PHASE2_QUICK_REFERENCE.md | Navigation + gotchas | Coding developers | 10KB | 15m |

---

## Key Decisions at a Glance

### Architecture
- **Data model**: Domain-first (musical capabilities drive design)
- **Pipeline**: 6 modular stages (pluggable at each stage)
- **Separation of concerns**: DSP / Domain / UI layers independent

### Analysis Engine
- **Phase 2**: Simple peak detection + Hungarian tracking
- **Phase 3+**: aubio integration + optional Sigmund~ masking
- **Decision rationale**: See ANALYSIS_ENGINE_DECISION.md

### UI/UX
- **Spectrogram**: Heatmap with viridis color map
- **Frequency axis**: Log scale (musical, perceptually uniform)
- **Filtering**: Frequency range slider + top N spinner
- **Test case**: Real speech (complex, inharmonic)

### Implementation
- **Timeline**: 4 weeks (Week 1-4)
- **Language**: Rust (backend) + React (frontend)
- **FFT**: FFTW (fastest, well-supported)
- **Testing**: Unit (50+) → Integration (10+) → E2E (3+)

---

## Document Cross-References

### If You Want to Understand...

**How the data flows**:
→ ANALYSIS_PIPELINE.md

**What data structures to build**:
→ DOMAIN_MODEL.md

**Why we chose aubio**:
→ ANALYSIS_ENGINE_DECISION.md

**How to code Week 1**:
→ PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 1-3)

**What partial filtering looks like**:
→ PHASE2_FINAL_DECISIONS.md

**How to debug when stuck**:
→ PHASE2_QUICK_REFERENCE.md (Gotchas section)

**Performance targets**:
→ PHASE2_QUICK_REFERENCE.md (Performance Targets table)

---

## Implementation Roadmap

```
┌─────────────────────────────────────────────────────────┐
│                    PHASE 2 (4 Weeks)                    │
└─────────────────────────────────────────────────────────┘

WEEK 1: Foundation
├── Step 1: Domain structures (domain.rs)
│   └── Partial, SpectralFrame, Analysis
├── Step 2: Audio loader (audio/loader.rs)
│   └── WAV file I/O
├── Step 3: Windowing (analysis/windowing.rs)
│   └── Overlapping frames with Hann window
└── Step 4: FFT pipeline (analysis/fft.rs)
    └── FFTW wrapper + ComplexSpectrum

WEEK 2: Algorithms
├── Step 5: Peak detection (analysis/peaks.rs)
│   └── Local maxima + parabolic interpolation
├── Step 6: Partial tracking (analysis/tracking.rs)
│   └── Hungarian algorithm for optimal assignment
├── Step 7: Pipeline integration (analysis/pipeline.rs)
│   └── Orchestrate all stages
└── Testing: Unit tests for each module

WEEK 3: Integration + UI
├── Step 8: Tauri IPC (src-tauri/src/main.rs)
│   └── Commands: analyze_audio, get_analysis
├── Step 9: React visualization (src/components/AnalysisView.tsx)
│   └── SpectrogramDisplay with viridis heatmap
└── Integration tests on real audio

WEEK 4: Polish
├── Performance optimization
├── Cross-platform build testing
├── Documentation + examples
└── Ready for user feedback
```

**See PHASE2_IMPLEMENTATION_ROADMAP.md for detailed code examples**

---

## Success Criteria

### End of Week 1
- ✅ All domain structures working
- ✅ WAV files loading successfully  
- ✅ FFT producing correct results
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

## Key Files to Create

```
src-tauri/src/analysis/
├── mod.rs                 (re-exports)
├── domain.rs              (Partial, SpectralFrame, Analysis)
├── pipeline.rs            (AnalysisPipeline orchestrator)
├── windowing.rs           (Apply Hann window)
├── fft.rs                 (FFTW wrapper)
├── peaks.rs               (Peak detection + interpolation)
└── tracking.rs            (Hungarian tracking algorithm)

src-tauri/src/audio/
├── mod.rs
└── loader.rs              (WAV file loading)

src/components/
├── AnalysisView.tsx       (Main view)
└── SpectrogramDisplay.tsx (Heatmap visualization)
```

**Existing files to update**:
- Cargo.toml (add dependencies)
- src-tauri/src/main.rs (add Tauri commands)
- docs/03-DEVELOPMENT-GUIDE.md (update for Phase 2)

---

## Common Questions

**Q: Why not use aubio in Phase 2?**
A: Faster iteration with simple peak detection. aubio integration in Phase 3 based on testing results. See ANALYSIS_ENGINE_DECISION.md.

**Q: Why disable confidence scoring?**
A: User indicated not useful for musical decisions. Saves time and processing. Can add in Phase 4+ if needed. See PHASE2_FINAL_DECISIONS.md.

**Q: What if FFTW linking fails on Windows?**
A: Fall back to pure Rust rustfft library (slower but portable). See PHASE2_QUICK_REFERENCE.md (Gotchas).

**Q: How do I test without real audio?**
A: Use synthetic sine waves to verify FFT correctness first. Then test on real speech. See PHASE2_IMPLEMENTATION_ROADMAP.md (Testing Strategy).

**Q: Is spectrogram rendering fast enough?**
A: Canvas rendering with cached color-mapped pixels should achieve 60 FPS. See PHASE2_FINAL_DECISIONS.md (Performance Requirements).

---

## Related Documentation

**Previous work** (Phase 1):
- docs/01-ARCHITECTURE-ANALYSIS.md (legacy reference)
- docs/00-PHASE1-SETUP.md (infrastructure)
- docs/02-MIGRATION-GUIDE.md (concepts)

**Reference materials**:
- spivac2018/sigmund~.c (analyzed in ANALYSIS_ENGINE_DECISION.md)
- README.md (project overview)

---

## Confidence & Next Steps

### Implementation Confidence: Very High ✅

- Domain model derived from musical capabilities (not forced)
- Sigmund~ thoroughly analyzed
- aubio + Hungarian are well-established, production-tested
- Clear separation of concerns enables testing and iteration
- Concrete code examples provided

### Risks: Low ✅

- FFI safety (contained in one module)
- FFTW linking (fallback exists)
- Performance (5-second target is conservative)

### Ready to Start

Upon reading all documents and approving the approach:
1. Create Git branch: `feature/phase-2-analysis`
2. Update Cargo.toml with refined dependencies
3. Begin Week 1 implementation (Steps 1-4)

---

## Document Maintenance

These documents are **complete and self-contained**. During Phase 2 implementation:

- ✅ Use as reference (don't rewrite)
- ✅ Note any discrepancies between design and reality
- ✅ Update PHASE2_FINAL_DECISIONS.md if requirements change
- ✅ Capture learnings in comments and code examples

After Phase 2:
- ✅ Move to Archive section of /docs
- ✅ Create PHASE3 documents for aubio integration
- ✅ Update README.md with Phase 2 completion status

---

## Quick Links

| Need Help With | Go To |
|---|---|
| Understanding data model | DOMAIN_MODEL.md |
| Understanding audio processing | ANALYSIS_PIPELINE.md |
| Understanding algorithm choice | ANALYSIS_ENGINE_DECISION.md |
| Implementing Week 1 | PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 1-4) |
| Implementing Week 2 | PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 5-7) |
| Implementing Week 3-4 | PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 8-9) |
| Debugging | PHASE2_QUICK_REFERENCE.md (Gotchas) |
| Performance | PHASE2_QUICK_REFERENCE.md (Performance Targets) |
| Testing strategy | PHASE2_QUICK_REFERENCE.md (Testing Pyramid) |

---

## Appendix: Reading Checklist

### Before Implementation Starts

- [ ] Read DOMAIN_MODEL.md completely
- [ ] Read ANALYSIS_PIPELINE.md completely
- [ ] Read ANALYSIS_ENGINE_DECISION.md (sections 1-3 essential)
- [ ] Read PHASE2_FINAL_DECISIONS.md (Decisions section)
- [ ] Skim PHASE2_IMPLEMENTATION_ROADMAP.md (get overview)
- [ ] Keep PHASE2_QUICK_REFERENCE.md open while coding

### During Week 1

- [ ] Refer to PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 1-4)
- [ ] Check PHASE2_QUICK_REFERENCE.md if stuck
- [ ] Validate against DOMAIN_MODEL.md structure

### During Week 2

- [ ] Refer to PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 5-7)
- [ ] Review ANALYSIS_PIPELINE.md stages 3-5
- [ ] Run unit tests frequently

### During Week 3

- [ ] Refer to PHASE2_IMPLEMENTATION_ROADMAP.md (Steps 8-9)
- [ ] Review PHASE2_FINAL_DECISIONS.md UI specs
- [ ] Integration tests on real audio

### During Week 4

- [ ] Run full test suite
- [ ] Check performance against targets in PHASE2_QUICK_REFERENCE.md
- [ ] Update README.md with Phase 2 completion

---

Generated: January 2026
SPIVAC Phase 2 Documentation Index
