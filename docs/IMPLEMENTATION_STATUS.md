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

Local Linux results: **105 tests passed**, with one manual measurement test
ignored by default: 3 domain, 45 session, 15 graph, 10 workspace,
27 evaluation and 5 integration tests. Coverage percentage has not been
measured. Cross-platform numerical equivalence and the complete session
conformance matrix have not been independently verified.

The reader limits the manifest and each uncompressed analysis chunk to
64 MiB and the archive to 100,000 entries. Save rejects an asset that
exceeds its declared size before writing it completely. These are
implementation limits, not format limits: larger otherwise-valid projects
are rejected explicitly.

## Performance observation

Run the small manual measurement with:

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features \
  measure_warm_and_uncached_frozen_evaluation -- --ignored --nocapture
```

On this Linux machine, in a debug build using the one-frame documented
fixture, 500 warm evaluations took approximately 430 ms versus 1.19 s with
a zero-byte cache; the warm run reported 500 hits and approximately 6.0 KiB
of estimated cached entries. This is a small, single run, not a
representative large-session benchmark or latency guarantee.

## Remaining work and risks

1. Complete independent format 1.0 conformance checks, especially URI/source
   access and relink reporting, exhaustive extensions and required fields,
   corrupt multi-chunk combinations, and resource exhaustion. Lazy loading
   does not verify unread chunk contents at session open.
2. The cache uses a linear LRU lookup and reserializes dependency paths on
   requests. It does not deduplicate concurrent in-flight jobs, cancel stale
   work, enforce worker backpressure or account for all allocations held by
   active callers. `AnalysisStore`'s public chunk cache is not independently
   budgeted. Large chunks, whole-view evaluation and long graph paths still
   need representative profiling and stronger memory controls.
3. Cached results assume that verified analysis assets remain immutable.
   Archive replacement or ordinary modification changes the cache key, but
   file metadata is not cryptographic proof: an in-place change preserving
   size and modification time can evade detection on a cache hit. Chunks are
   rehashed when loaded, not on every cached evaluation.
4. Expand multi-layer, live-selection, large-manifest and multi-platform
   integration tests. Establish and verify a floating-point compatibility
   policy; bit-identical results across architectures are not guaranteed.
   Coverage has not been measured.
5. Cache-hit/miss and scoped workloads need release-build, realistic
   large-analysis benchmarks. The current measurement only demonstrates
   behavior on a tiny fixture.

## Recommended next phase

Finish these core validation and scalability gaps before implementing the
analysis engine. Hungarian tracking remains a future analysis capability;
its tracks represent inferred continuity, not musical objects.
