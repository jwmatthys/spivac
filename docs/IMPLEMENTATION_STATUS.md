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
| `session` | Format 1.0 manifest validation, atomic ZIP save/load, immutable in-memory archive snapshots, duplicate JSON-key rejection, lazy chunk SHA-256 verification, multi-chunk round trips, linked-source status and identity-checked relinking. URI handling currently supports a conservative subset of format-valid links. |
| `analysis` | On-demand verified JSONL chunks; frame, observation and track lookup; explicit full-analysis integrity verification. |
| `graph` | DAG, topological order, node and selection-reference validation, cycle detection and parameter validation. |
| `workspace` | Atomic workspace transactions, undo/redo and immutable-object checks. Branch checkout is represented by a validated workspace transition. |
| `evaluation` | Source, freeze, gain, filter, quantize, transpose, set-frequency and set-amplitude evaluation; scoped temporal frames; captured and live selections; shareable disposable result cache. |
| `tests/core_integration.rs` | Save/load and evaluation without source audio, branch checkout, undo/redo, comparison slots and shared cache reuse. |

Analysis tracks are inferred continuity, not voices or instruments. No new
analysis, FFT, playback, spectrogram or UI implementation is included.

## Evaluation and caching

`Evaluator::evaluate_frames` decodes overlapping chunks for frame-local
operations. Session open reads the entire archive into memory; each analysis
store hashes those immutable bytes once on its first evaluation request.
Freeze requests its resolved frame and neighbors, extending the
search across equal timestamps. Captured selections first resolve against
the requested input; missing members are searched incrementally in upstream
chunks rather than materializing the complete timeline. A missing member can
still require reading every chunk. A whole-view request intentionally returns
the entire materialized view. Scoped reads validate the chunks they touch;
cross-chunk ordering and analysis-wide observation uniqueness require
`AnalysisStore::verify_all()`.

`EvaluationCache` can be shared by evaluators using `with_cache`. Keys include
the evaluator version, exact scope, ordered node path, referenced selection
definitions, analysis metadata, source provenance and the SHA-256 of the
captured archive bytes.
Key equality compares the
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

Local Linux results: **130 tests passed**, with three manual measurements
ignored by default. The 100,000-frame measurement was rerun and passed with
snapshots; the 10,000-frame result below is from the earlier implementation.
Mutation regression tests now check the explicitly selected snapshot/reload
boundary rather than immediate detection by already-loaded stores.
Strict core-only Clippy passes. The source-instrumented results and numeric
comparison policy are in [COVERAGE_REPORT.md](COVERAGE_REPORT.md). The
format audit and its gaps are in
[FORMAT_CONFORMANCE_REPORT.md](FORMAT_CONFORMANCE_REPORT.md).
The numerical golden test passed on Linux, Windows and macOS for committed
baseline `b107103`; broader numerical equivalence and the current cache
identity changes require broader verification. The core-test steps for
commit `f981344` passed on Linux, Windows and macOS in
[CI run 47629843002](https://github.com/jwmatthys/spivac/actions/runs/47629843002);
the expanded URI changes have only been tested on Linux.

The reader limits the manifest and each uncompressed analysis chunk to
64 MiB and the archive to 100,000 entries. Save rejects an asset that
exceeds its declared size before writing it completely. These are
implementation limits, not format limits: larger otherwise-valid projects
are rejected explicitly.

## Performance observation

The release-mode synthetic 100,000-frame fixture passed with snapshots:
save 4.26 s, open 6.91 ms, first frame 33.57 ms, subsequent freeze 6.34 ms,
and 40 repeated graph evaluations 14.94 ms. Peak test-process RSS was
180,384 KiB, including fixture creation. These are single Linux measurements, not
steady-state memory or performance guarantees. Workload, cache statistics,
limitations and reproduction steps are in
[CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md).

## Remaining work and risks

1. **Implementation:** complete format 1.0 conformance: the URI parser accepts
   only a subset of legal file URI paths; consent and portability warning integration, all
   extension cases, and adversarial resource and container cases remain.
   Lazy loading does not verify unread chunk contents or cross-chunk
   invariants at session open. Relinking verifies the candidate at inspection
   time, not at a subsequent use.
2. The cache uses a linear LRU lookup and reserializes dependency paths on
   requests. It does not deduplicate concurrent in-flight jobs, cancel stale
   work, enforce worker backpressure or account for all allocations held by
   active callers. `AnalysisStore`'s public chunk cache is not independently
   budgeted. Large chunks, whole-view evaluation and long graph paths still
   need broader profiling and stronger memory controls.
3. **Snapshot memory:** session open reads the entire archive, including
   embedded audio, into memory with no snapshot-size or aggregate memory
   limit. Large or hostile archives can exhaust memory. The initial fingerprint
   still costs O(archive size) per store. A concurrent rewrite during capture
   is not synchronized into a transactional filesystem snapshot. External
   changes after capture are not detected until reload. SHA-256 is an
   integrity check, not authentication.
4. **Verification:** run the current source-link tests natively on Windows and
   macOS, including absolute paths and platform-specific rejection cases.
   Expand multi-layer, live-selection and multi-platform integration tests.
   The documented numerical golden cases passed on all three platforms at
   the committed baseline, but broader cases and discrete boundary decisions
   need verification.
5. The synthetic scale tests use a single project head for their alternating
   branches and only frozen graph outputs. Larger distinct branch histories,
   long paths, full-timeline operations, concurrency and real-world audio
   data require additional testing.

## Recommended next phase

**Decision: NO**, the foundation is not complete. Remaining blockers are
native Windows/macOS verification of the current source-link and snapshot
changes; the unbounded whole-archive snapshot memory risk; outstanding
format-conformance and resource-limit verification; and safe source-consumer
authorization/verification integration. Current snapshots deliberately
do not detect on-disk changes until reload. Once the exit
criteria are met, the requested order is WAV loading, rustfft, peak detection,
then Hungarian tracking. Tracks represent inferred continuity, not musical
objects.
