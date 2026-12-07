# Core implementation status

## Status: Windows verified; current-revision macOS verification outstanding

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

Previously verified on Linux: **135 tests passed**, with three manual
measurements ignored by default. The 100,000-frame measurement was rerun and
passed with snapshots; the 10,000-frame result below is from the earlier
implementation. Strict core-only Clippy passed. The source-instrumented
results and numeric comparison policy are in [COVERAGE_REPORT.md](COVERAGE_REPORT.md).

**Verified locally on native Windows (2026-12-07):** Windows 11 Home
10.0.26300 (build 26300), x64 / `x86_64-pc-windows-msvc`; rustc and Cargo
1.99.0, Node 24.20.0, npm 12.2.3. The requested core test command passed:
136 passed, 3 ignored, 0 failed (139 discovered, including the 0-test
doc-test target). The separately requested `source_links` command passed all
12 tests, including Windows-only path-rejection tests. Strict no-default-
features all-target Clippy passed with `-D warnings`.

`npm ci` succeeded. The exact `npm run build -- --target
x86_64-pc-windows-msvc` invocation was rejected by npm 12 with
`EUNKNOWNCONFIG` before the script ran. The direct equivalent
`npx tauri build --target x86_64-pc-windows-msvc` succeeded and generated:
`src-tauri/target/x86_64-pc-windows-msvc/release/bundle/msi/spivac_0.1.0_x64_en-US.msi`
(4,022,272 bytes) and
`src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/spivac_0.1.0_x64-setup.exe`
(2,701,138 bytes). The full app build emitted three Rust warnings; the
requested strict no-default-features Clippy command emitted none.

The numerical golden test passed on Linux, Windows and macOS for committed
baseline `b107103`. The core-test steps for commit `f981344` passed on Linux,
Windows and macOS in [CI run 47629843002](https://github.com/jwmatthys/spivac/actions/runs/47629843002).
Those historical results do not verify the current revision's expanded URI,
snapshot and cache-identity changes on macOS. The format audit and its
remaining gaps are in [FORMAT_CONFORMANCE_REPORT.md](FORMAT_CONFORMANCE_REPORT.md).

The reader limits the manifest and each uncompressed analysis chunk to
64 MiB, archives to 100,000 entries, and compressed in-memory snapshots to
512 MiB. Snapshot reads reject a known over-limit size before allocation and
cap reads if the file grows after metadata inspection. Save rejects an asset
that exceeds its declared size before writing it completely. These are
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

1. **Verification blocker:** run the current core and source-link tests on
   native macOS. Current-revision core tests, Windows-specific URI behavior,
   strict Clippy and the Windows installer build passed on native Windows.
   The older macOS baseline runs do not cover the current URI, relink,
   snapshot and cache-identity changes.
2. **Accepted limitation:** the 512 MiB snapshot cap is per archive, not a
   process-wide memory budget. Multiple snapshots, decoded chunks and
   caller-held views can collectively exceed available memory. Large archive
   files above the cap are deliberately rejected.
3. **Accepted source-access limitation:** the core documents caller
   authorization and hashes bytes from an open file handle during inspection
   or relink. It returns a path/status, not a durable verified handle; a
   consumer must reopen and verify the actual handle it reads. No UI or source
   consumer is included in this phase.
4. Session open does not verify unread chunk contents or cross-chunk
   invariants. Full integrity requires explicit `AnalysisStore::verify_all()`.
   ZIP64/encryption/BOM adversarial cases and aggregate hostile archive
   workloads remain outside the verified matrix.
5. The cache uses a linear LRU lookup and reserializes dependency paths on
   requests. It does not deduplicate concurrent in-flight jobs, cancel stale
   work, enforce worker backpressure or account for all allocations held by
   active callers. `AnalysisStore`'s public chunk cache is not independently
   budgeted. Large chunks, whole-view evaluation and long graph paths still
   need broader profiling and stronger memory controls.
6. The initial fingerprint costs O(archive size) once per `AnalysisStore`.
   A concurrent rewrite during capture is not synchronized into a
   transactional filesystem snapshot. External changes after capture are not
   detected until reload. SHA-256 is an integrity check, not authentication.
7. Expand multi-layer, live-selection and multi-platform integration tests.
   The documented numerical golden cases passed on all three platforms at
   the committed baseline, but broader cases and discrete boundary decisions
   need verification.
8. The synthetic scale tests use a single project head for their alternating
   branches and only frozen graph outputs. Larger distinct branch histories,
   long paths, full-timeline operations, concurrency and real-world audio
   data require additional testing.

## Recommended next phase

**Decision: NO**, the foundation is not complete: current-revision native
macOS verification remains a blocker. Native Windows validation now passes.
The bounded snapshot policy and core source-access contract are implemented,
and Session Format 1.0 explicitly rejects percent-encoded path separators.
Unread-chunk integrity, aggregate memory use, and post-check file replacement
are explicit limitations, not claims of verified behavior.
Current snapshots deliberately do not detect on-disk changes until reload. Once the exit
criteria are met, the requested order is WAV loading, rustfft, peak detection,
then Hungarian tracking. Tracks represent inferred continuity, not musical
objects.
