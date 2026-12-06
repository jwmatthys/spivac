# Core implementation status

## Status: foundation in progress

The core supports saved analyses, transformation evaluation, non-destructive
workspace history and branch round trips without an analysis engine. The
current tests exercise the requested end-to-end flow locally, but the
accepted session and caching specifications have not yet been completely
verified or implemented. Do not start analysis-engine work on the strength
of these tests alone.

## Implemented

| Module | Current implementation |
| --- | --- |
| `domain` | Typed IDs and serializable session, analysis, selection, graph, revision, command and playback records. |
| `session` | Format 1.0 manifest validation, atomic ZIP save/load, duplicate JSON-key rejection, lazy SHA-256 verification, multi-chunk round trips and tested extension preservation. Missing archive assets include their paths in errors. |
| `analysis` | On-demand verified JSONL chunks; frame, observation and track lookup; explicit full-analysis integrity verification. |
| `graph` | DAG, topological order, node and selection-reference validation, cycle detection and parameter validation. |
| `workspace` | Atomic workspace transactions, undo/redo and immutable-object checks. Branch checkout is represented by a validated workspace transition. |
| `evaluation` | Source, freeze, gain, filter, quantize, transpose, set-frequency and set-amplitude evaluation; scoped temporal frames; captured and live selections; shareable disposable result cache. |
| `tests/core_integration.rs` | Save/load and evaluation without source audio, branch checkout, undo/redo, comparison slots and shared cache reuse. |

Analysis tracks are inferred continuity, not voices or instruments. No new
analysis, FFT, playback, spectrogram or UI implementation is included.

## Evaluation and caching

`Evaluator::evaluate_frames` requests overlapping chunks for frame-local
operations. Freeze requests its resolved frame and neighbors, extending the
search across equal timestamps. Captured selections first resolve against
the requested input; missing members are searched incrementally in upstream
chunks rather than materializing the complete timeline. A missing member can
still require reading every chunk. A whole-view request intentionally returns
the entire materialized view. Scoped reads validate the chunks they touch;
cross-chunk ordering and analysis-wide observation uniqueness require
`AnalysisStore::verify_all()`.

`EvaluationCache` can be shared by evaluators using `with_cache`. Keys include
the evaluator version, exact scope, ordered node path, referenced selection
definitions, analysis metadata, source provenance and archive identity
(canonical path, size and modification time). Key equality compares the
complete encoded key, not just a hash. New dependencies use new keys;
old branch and undo results remain reusable until eviction. Results are
published only after successful evaluation; cache misses and eviction never
start analysis. The LRU has a configurable **estimated** byte budget
(64 MiB by default); its estimates are not a process-wide memory limit.
Caller-held views remain alive after eviction.

## Verification

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
cargo clippy --manifest-path src-tauri/Cargo.toml --no-default-features --all-targets -- -D warnings
```

Local Linux results: **113 tests passed**, with three manual measurements
ignored by default; both large measurements were run separately and passed.
Strict core-only Clippy passes. The source-instrumented results and numeric
comparison policy are in [COVERAGE_REPORT.md](COVERAGE_REPORT.md). The
format audit and its gaps are in
[FORMAT_CONFORMANCE_REPORT.md](FORMAT_CONFORMANCE_REPORT.md).
Cross-platform numerical equivalence is not yet verified.

The reader limits the manifest and each uncompressed analysis chunk to
64 MiB and the archive to 100,000 entries. Save rejects an asset that
exceeds its declared size before writing it completely. These are
implementation limits, not format limits: larger otherwise-valid projects
are rejected explicitly.

## Performance observation

The release-mode synthetic 10,000- and 100,000-frame fixtures passed.
The 100,000-frame run saved in 4.27 s, reopened its manifest in 7.03 ms,
and inspected one frame in 6.12 ms; peak test-process RSS was 176,628 KiB,
including fixture creation. These are single Linux measurements, not
steady-state memory or performance guarantees. Workload, cache statistics,
limitations and reproduction steps are in
[CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md).

## Remaining work and risks

1. Complete format 1.0 conformance: URI syntax and resolution, linked-source
   access/identity and relink reporting, all extension variants, and
   adversarial resource and container cases. Lazy loading does not verify
   unread chunk contents or cross-chunk invariants at session open.
2. The cache uses a linear LRU lookup and reserializes dependency paths on
   requests. It does not deduplicate concurrent in-flight jobs, cancel stale
   work, enforce worker backpressure or account for all allocations held by
   active callers. `AnalysisStore`'s public chunk cache is not independently
   budgeted. Large chunks, whole-view evaluation and long graph paths still
   need broader profiling and stronger memory controls.
3. Cached results assume that verified analysis assets remain immutable.
   Archive replacement or ordinary modification changes the cache key, but
   file metadata is not cryptographic proof: an in-place change preserving
   size and modification time can evade detection on a cache hit. Chunks are
   rehashed when loaded, not on every cached evaluation.
4. Expand multi-layer, live-selection and multi-platform integration tests.
   The documented numerical policy is tested locally but has not been
   verified across architectures; discrete boundary decisions need special
   attention.
5. The synthetic scale tests use a single project head for their alternating
   branches and only frozen graph outputs. Larger distinct branch histories,
   long paths, full-timeline operations, concurrency and real-world audio
   data require additional testing.

## Recommended next phase

Resolve the documented conformance and integrity gaps and verify supported
platforms before proceeding to rustfft, WAV loading, peak detection and
Hungarian tracking in that order. Tracks represent inferred continuity, not
musical objects.
