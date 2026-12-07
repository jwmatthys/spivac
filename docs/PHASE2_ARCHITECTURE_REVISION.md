# PHASE 2 ARCHITECTURE REVISION: Compositional Focus

## Critical Redirect

The user has clarified a fundamental architectural principle:

> SPIVAC is NOT a spectral analysis tool.
> SPIVAC is a spectral composition instrument.
> Analysis is source material, not the product.
> The transformation engine is the product.

This requires significant shifts in:
1. Architecture philosophy
2. FFT library choice
3. Pipeline design
4. Domain model focus
5. Priority hierarchy

---

## Philosophy Shift: From Analysis-Centric to Composition-Centric

### Old Philosophy (❌ Incorrect)
```
Audio → FFT Analysis → Peak Detection → Tracking → Everything Else

Design goal: Most accurate spectral analysis
```

### New Philosophy (✅ Correct)
```
Audio → Analysis → Observations → Tracked Partials → Musical Objects → Operations → Composition

Design goal: Maximum musical flexibility and transformability
```

**Impact**: The analysis pipeline no longer defines the application. The domain model defines the application, and the analysis pipeline feeds it.

---

## FFT Library Recommendation: Reversed

### Old Recommendation (❌ Reconsidered)
- Primary: FFTW (fastest, C FFI)
- Fallback: rustfft

**Reasoning**: "Optimize for speed"

### New Recommendation (✅ Correct)
- Primary: rustfft (pure Rust)
- Alternative: realfft (real-valued FFT specialization)
- Support: rayon parallelization for frames

**Reasoning**:
- Easier cross-platform builds (no C dependency management)
- Simpler CI/CD (no libfftw linking issues on Windows/Mac/Linux)
- Easier Tauri packaging (no native dependencies)
- Easier contributor onboarding (pure Rust ecosystem)
- Easier Windows support (no MSVC/vcpkg complexity)

**When to Optimize**:
- Profile first, optimize later
- For typical workloads (single audio file offline analysis), measure before
  introducing parallelism or another FFT backend.
- Complexity and maintainability > maximum throughput

---

## Priority Reordering: What Really Matters

### Old Priorities (❌ Wrong Emphasis)
1. Maximum analysis accuracy
2. Benchmark performance
3. DSP sophistication

### New Priorities (✅ Correct Emphasis)
1. **Musical flexibility** - Can users do interesting things?
2. **Transformability** - Can operations modify spectrum creatively?
3. **Interactive exploration** - Can users iterate quickly?
4. **Future compositional workflows** - Does architecture enable advanced features?
5. **Maintainable architecture** - Can contributors extend it?

**Impact on Decision-Making**:
- Simple analysis > sophisticated analysis (if simple enables transformations)
- Maintainable code > maximum performance (until proven bottleneck)
- Modular design > integrated system
- User experimentation > algorithm rigor

---

## Domain Model Implications

### What Changes

The domain model must NOT be driven by analysis output.

Instead, ask: **"What data must we have to support all these operations?"**

#### Operations That Benefit from Partial Tracking
- Partial Trajectory Manipulation (vibrato, glissando, fade)
- Spectral Morphing (align frames)
- Freeze States (retain trajectory provenance when available)

**Domain Impact**: PartialTrack becomes essential (not "nice to have")

#### Operations That May Use a Fundamental Reference
- Harmonic Stretching (need F0 reference)
- Harmonic Re-voicing (map to harmonic series)
- Some harmonic-context-aware quantization modes (ordinary scale quantization
  can map individual frequencies without F0)

**Domain Impact**: Session needs F0 field (or derived from Analysis)

#### Operations That Require Musical Objects (Beyond Raw Partials)
- Spectral Regions (time + frequency groups)
- Harmonic Groups (1st, 3rd, 5th harmonic, etc.)
- User-defined Collections

**Domain Impact**: Region and Group types are first-class, not afterthoughts

#### Operations That Require Frozen Frames
- Spectral Freeze (snapshot)
- Composite Operations (combining multiple frozen states)
- Versioning (multiple edits to same frame)

**Domain Impact**: FrozenFrame is persistent part of Session

### What Stays the Same

✅ Immutable Analysis pattern (never modify after creation)
✅ Transformation composition (chain operations)
✅ UndoableCommand (reversible operations)
✅ Session as central container

---

## Analysis Pipeline: Modular & Replaceable

### Core Principle

The analysis engine **must not define the domain model**.

Downstream systems should NOT depend on specific analysis output format.

#### Phase 2: Minimal Analysis
```
Audio → Windowing → FFT (rustfft) → Peak Detection → Hungarian Tracking → Analysis
```

**Simple peak detection**:
- Local maxima in FFT magnitude
- Parabolic frequency interpolation
- Magnitude threshold filtering
- Hungarian assignment of peaks to active tracks, with explicit unmatched
  observations and tracks

**What it produces**:
- SpectralFrame[] with Partials
- Stable track IDs and time-indexed trajectories within the completed analysis
- Observations and trajectories as evidence for musical objects, not musical
  objects or guaranteed physical voices in themselves

#### Phase 3: Upgrade Analysis (Optional)
```
Audio → Alternative Analysis Backend → Observations → Tracking → Analysis
```

**When needed** (based on user testing):
- If simple peak detection insufficient
- If Sigmund~ masking would help
- If user feedback indicates quality issues

**How to swap**:
- Replace peaks.rs implementation
- Implement aubio peak picker
- Same domain contract for observations, identities, and trajectories
- No downstream changes needed

#### Phase 4+: Machine Learning (Future)
```
Audio → Pre-processing → Neural Network → Partial Extraction → Analysis
```

**Could be added later** because:
- Domain model defined independently
- Analysis format unchanged
- Just another implementation of Analysis step

### Key Insight

**The analysis engine is a plugin.** The domain model is the architecture.

---

## Revised Implementation Strategy

### Phase 2: Focus on Composition Foundation

NOT: "Get the best analysis"
BUT: "Build the best compositional interface"

**Deliverables**:
1. ✅ Domain model (Partial, Analysis, FrozenFrame, Region, etc.)
2. ✅ Simple peak detection (rustfft) and Hungarian partial tracking
3. ✅ Core operations (Freeze, Transpose, Filter, Quantize)
4. ✅ Interactive UI (visualize frozen frames, edit frequencies)
5. ✅ Testing infrastructure

**NOT in Phase 2**:
- aubio integration
- Advanced peak detection and F0 estimation
- Trajectory manipulation
- Generative processes
- Spectrum morphing

### Phase 3: Enhance Analysis (If Needed)

User testing determines this.

If simple peak detection works → improve UI/UX
If analysis quality limits composition → upgrade to aubio

### Phase 4+: Advanced Operations

Build on solid Phase 2 foundation.

---

## Updated Success Criteria

### Phase 2 (Revised)

NOT: "Accurate analysis in <5 seconds"
BUT: "Usable compositional interface"

**Week 1**: Domain model, audio loading, rustfft, frame generation
**Week 2**: Peak detection, Hungarian tracking, trajectories, pipeline integration
**Week 3**: Freeze, transposition, filtering, scale quantization
**Week 4**: UI refinement, user testing, performance profiling

**Key Success Metric**: 
- User can freeze frame → edit partials → hear changes

NOT:
- Peaks match Melodyne output
- FFT analysis time <100ms

---

## Implications for Existing Documents

### DOMAIN_MODEL.md
✅ **Mostly correct**, but emphasize:
- Partial tracking is ESSENTIAL (not "nice to have")
- FrozenFrame is first-class (not ephemeral UI state)
- Region type is ESSENTIAL (not optional)
- Operations drive domain design (not vice versa)

### ANALYSIS_PIPELINE.md
⚠️ **Needs major revision**:
- De-emphasize "optimal algorithm" language
- Emphasize "pluggable backend"
- Remove confidence scoring (user: not useful)
- Add: analysis as one-time computation, not bottleneck

### ANALYSIS_ENGINE_DECISION.md
⚠️ **Completely revised**:
- Change recommendation from FFTW to rustfft
- Emphasize maintainability over performance
- Defer aubio to Phase 3 (not Phase 2)
- Remove: "sub-2kHz accuracy is critical"

### PHASE2_IMPLEMENTATION_ROADMAP.md
⚠️ **Significant changes**:
- Week 1-2: Focus on domain model, not perfect analysis
- Week 3-4: Focus on UI for compositional interaction
- Downgrade analysis sophistication
- Upgrade UI/UX priorities

### PHASE2_FINAL_DECISIONS.md
✅ **Generally aligns** with new direction (viridis, log-frequency, focus on operations)

### PHASE2_QUICK_REFERENCE.md
⚠️ **Update**:
- Architecture diagram: show compositional focus
- Decision matrix: explain rustfft choice
- Performance targets: relax for rustfft

---

## Questions for Clarification

1. **Partial Tracking: Decided**
   - Hungarian tracking and trajectory generation are essential in Phase 2.
   - Later analysis backends remain replaceable.

2. **Fundamental Frequency Detection: Phase 2 or Phase 3?**
   - Some operations need F0 (harmonic stretching, re-voicing)
   - Recommend: User input + simple autocorrelation (Phase 2)
   - Upgrade to sophisticated F0 detector later

3. **FrozenFrame Editing: Phase 2 or Phase 3?**
   - Current recommendation: Phase 2 (direct frequency/amplitude editing)
   - Later: Trajectory manipulation (vibrato, glissando)

4. **Region Support: Phase 2 or Phase 3?**
   - Basic regions (frequency range, time range) in Phase 2
   - Boolean operations (union, intersection) in Phase 3?

5. **Which Operations First?**
   - Current order: Freeze → Transpose → Filter → Quantize
   - Any reordering based on user preference?

---

## Revised Architecture Diagram

```
┌─────────────────────────────────────────────────┐
│          User Compositional Intent              │
│  "Freeze this moment, raise pitch, remove bass" │
└──────────────────┬──────────────────────────────┘
                   │
┌──────────────────▼──────────────────────────────┐
│         Compositional Operations               │
│  Freeze → Transpose → Filter (all reversible)  │
└──────────────────┬──────────────────────────────┘
                   │
┌──────────────────▼──────────────────────────────┐
│          Domain Model                          │
│  Partial, Analysis, FrozenFrame, Region,       │
│  Transformation, Session, UndoableCommand      │
└──────────────────┬──────────────────────────────┘
                   │
┌──────────────────▼──────────────────────────────┐
│          Analysis Engine (Pluggable)           │
│  Phase 2: rustfft + Hungarian tracking         │
│  Later: optional alternative analysis backends │
│  Phase 4+: ML-based, etc.                      │
└──────────────────┬──────────────────────────────┘
                   │
┌──────────────────▼──────────────────────────────┐
│          Audio I/O                             │
│  Load WAV → Analyze → Visualize → Export       │
└─────────────────────────────────────────────────┘
```

**Key**: Analysis is BOTTOM layer (source material), NOT top layer (product).

---

## Revised Technology Choices

| Choice | Old | New | Reason |
|--------|-----|-----|--------|
| **FFT Library** | FFTW | rustfft | Maintainability, CI/CD, Tauri |
| **Tracking** | Nearest-neighbor proposal | Hungarian (Phase 2) | Preserve temporal musical structure |
| **Confidence Scoring** | Included | Omitted | Not useful musically |
| **UI Focus** | Accurate spectrogram | Editable frozen frames | Compositional interaction |
| **Analysis Priority** | Accuracy | Pluggability | Experiment with different backends |
| **Performance Target** | <5s for 10s audio | "Fast enough" for real-time interaction | Profiling-driven optimization |

---

## Implementation Order (Revised)

### Week 1: Domain + I/O + Frames
1. Domain model structures
2. WAV loading
3. Simple FFT via rustfft
4. Windowing and frame generation

### Week 2: Analysis Integration
1. Simple peak detection
2. Hungarian partial tracking
3. Generate time-indexed trajectories
4. Integrate and test the analysis pipeline

### Week 3: Core Operations
1. Spectral Freeze (UI + data model)
2. Frequency Transposition
3. Partial Filtering
4. Scale Quantization

### Week 4: UI Refinement and Polish
1. User testing (most important!)
2. Bug fixes based on feedback
3. Performance profiling; optimize only if needed

## Tracking Contract

Tracking preserves useful temporal structure even when peak detection is
simple. Phase 2 uses pure-Rust Hungarian assignment, not greedy
nearest-neighbor matching. For each frame, match active tracks to observations
using an explicitly defined cost and admissibility gates; allow unmatched
observations to start tracks and unmatched tracks to end or remain active
through a bounded gap. Inadmissible matches must not be forced by assignment.
The exact cost weights, gap policy, and implementation/library are still design
choices to validate, not settled numerical requirements.

An analysis records observation timestamps and track identities so trajectories
can be reconstructed without inventing observations in gaps. A track ID is
stable within a saved analysis, not a promise of identity across reanalysis or
different backends. Tracks are inferred evidence: crossing peaks, missing peaks,
and ambiguous assignments can still produce identity errors. Hungarian
assignment minimizes the chosen frame-level cost; it does not guarantee
perceptual or musical identity.

Validate one-to-one assignment, a case where greedy matching gives a worse
total cost, births, deaths, gaps, gated matches, and ambiguous or crossing
trajectories. Confirm that replacing the analysis backend preserves the
downstream observation/trajectory contract.

## Phase 4: Spectral Morphing

Spectral morphing operates on extracted analyses, not directly on audio files:

```text
Analysis A → Extract Region
Analysis B → Extract Region
Track Correspondence → Spectral Region Matching → Spectral Morph
```

Track Correspondence, Spectral Region Matching, and Spectral Morphing are
implemented as explicit relationship and transformation layers over extracted
analyses. Morphing consumes a persisted `RegionMatch`, uses its recorded track
pairs, and materializes a new persistable analysis.

---

## Critical Insight

The analysis in Phase 2 does NOT need to be great. It just needs to be:
- Good enough to explore musically
- Pluggable so we can improve it later
- Simple enough to maintain

The operations and UI are what make SPIVAC useful. Perfect analysis is pointless if the operations are limited or UI is clunky.

---

Generated: January 2026
Phase 2 Architectural Revision
