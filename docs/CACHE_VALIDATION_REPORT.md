# Cache and large-session validation

## Method and results

**Historical baseline, before immutable snapshots:** one release-mode run per
fixture on Linux x86_64, Intel Celeron G5900T
(two reported CPUs), rustc 1.100.1 / LLVM 23.1.5. Fixtures contain eight
observations and inferred track IDs per frame, 256-frame JSONL chunks, 128
workspace snapshots, 32 sequential gain nodes and a transpose alternative.
The history alternates branches **with the same project head**; different
project-head branch behavior is exercised by the smaller integration test,
not the scale fixture. Data is synthetic and compresses unusually well.

| Measurement | 10,000 frames | 100,000 frames |
| --- | ---: | ---: |
| Observations / chunks | 80,000 / 40 | 800,000 / 391 |
| JSONL / ZIP bytes | 9,063,083 / 377,783 | 91,661,407 / 3,743,991 |
| Create fixture | 91.8 ms | 832 ms |
| Save / reopen manifest | 376 ms / 2.94 ms | 4.249 s / 7.16 ms |
| Construct evaluator | 1.12 ms | 1.46 ms |
| Inspect one frame / freeze | 18.79 ms / 30.71 ms | 144.42 ms / 263.50 ms |
| Evaluate both graph outputs | 276.42 ms | 2.748 s |
| 40 repeated evaluations | 245.50 ms | 2.365 s |
| 10 undo + 10 redo | 45.35 ms | 52.56 ms |
| Resave | 384 ms | 4.829 s |
| Cache hits / misses / evictions | 42 / 38 / 29 | 42 / 38 / 33 |
| Final cache estimated bytes | 120,638 | 419,964 |
| Peak RSS | 23,028 KiB | 176,548 KiB |

Peak RSS is for the **whole test process**, including generation and holding
all uncompressed fixture bytes, validation, archive save/load, views and
history; it is not the cache's memory or a steady-state application measure.
Times are single observations, not latency guarantees or comparisons across
platforms. Saving includes full analysis verification. The graph timings
above cover frozen eight-observation outputs, not full-timeline evaluation.
The fixture checks manifest round-trip equality, expected result values,
repeated equality, eviction, undo/redo restoration and identical graph
outputs recomputed after the second save. It does not compare every reloaded
chunk individually.

For comparison, the previous single 100,000-frame run before archive hashing
reported 6.26 ms for one-frame inspection and 14.76 ms for 40 warm
evaluations. The new measurements are single runs, not controlled benchmark
distributions. Hashing reads the entire **compressed archive**, potentially
multiple times per evaluation, even for one-frame scopes and cache hits.
Only needed analysis chunks are decoded, but raw I/O is no longer localized.
At that baseline CPU and I/O scaled with archive size and repeated key checks.
The current implementation and its tradeoffs are measured below.

## Historical archive-hash instrumentation

Two instrumented, single-threaded release runs used the same 100,000-frame
fixture and Linux x86_64 Celeron G5900T / rustc 1.100.1 environment described
above. The archive was 3,743,991 bytes. Counters recorded completed
`AnalysisStore::cache_identity` calls and bytes actually fed into SHA-256;
timers recorded elapsed wall time both for the file-read-plus-hash loop and
inside SHA-256 updates/finalization. These are not CPU-time measurements:
scheduling and instrumentation overhead are included. Reads were warm in the
OS file cache. The temporary instrumentation was removed after measurement.
Uncompressed chunk-verification hashes and linked-source hashes are excluded.

| Phase | Archive hashes | Bytes hashed | Total, runs 1 / 2 | Read + hash, runs 1 / 2 | SHA calls, runs 1 / 2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Session open | 0 | 0 | 7.29 / 8.16 ms | 0 | 0 |
| Analysis-store creation | 0 | 0 | 0.090 / 0.074 ms | 0 | 0 |
| Evaluator construction | 0 | 0 | 1.80 / 1.43 ms | 0 | 0 |
| One-frame source-scope miss, one chunk | 7 | 26,207,937 | 145.73 / 162.72 ms | 139.51 / 153.81 ms | 133.75 / 140.70 ms |
| Same scope, cache hit | 2 | 7,487,982 | 39.09 / 51.95 ms | 38.80 / 51.62 ms | 37.70 / 43.44 ms |
| Neighboring one-frame scope, cache miss | 7 | 26,207,937 | 140.98 / 153.47 ms | 134.71 / 146.91 ms | 131.54 / 140.91 ms |
| Freeze miss, three-frame input in one chunk | 13 | 48,671,883 | 257.28 / 270.28 ms | 250.03 / 262.37 ms | 244.29 / 254.73 ms |
| Same freeze, cache hit | 3 | 11,231,973 | 58.36 / 62.11 ms | 57.88 / 61.56 ms | 56.55 / 59.29 ms |
| Same one-frame scope, 20 cache hits | 40 | 149,759,640 | 773.61 / 826.93 ms | 768.07 / 820.39 ms | 751.10 / 786.75 ms |

These are counts for this graph and request, not fixed counts for all
operations. In the one-frame source miss, five hashes construct/check keys
and two bracket the chunk read. The freeze miss includes its own key checks
and the nested scoped miss. A scoped hit hashes twice: once for lookup and
once before return. A whole-view/freeze hit hashes three times: initial
request, cache lookup and final consistency check. More graph nodes, chunks,
selection searches or freeze-neighbor requests can add hashes.

At that baseline digests appeared in stored keys and the resident-chunk
identity, but were **not memoized**: every `cache_identity` invocation reopened
and hashed the full archive. Consequently repeated frame inspections,
including cache hits, rehashed it. The instrumented one-frame miss spent 94.5–95.7% of
elapsed time in the archive read-and-hash loop; SHA calls alone accounted
for 86.5–91.8%. This strongly supports hashing as the dominant cause of the
earlier 144.42 ms inspection, although that earlier run was not itself
instrumented and exact attribution to that observation is not possible.
These results do not justify weakening content validation or optimizing
hashing without a separate correctness-preserving design.

## Immutable-snapshot measurements

The user selected in-memory snapshot semantics: opening captures the archive
bytes, rejecting files larger than **512 MiB** before reading them, and each
`AnalysisStore` lazily hashes that immutable snapshot once.
All chunk reads and saved assets use those captured bytes. A later disk change
does not affect an existing session; reload to observe it. This intentionally
replaces the earlier tests' immediate-mutation-detection behavior.

One instrumented release run on the same Linux machine and 3,743,991-byte
fixture recorded the following. Timings are wall-clock observations, not
guarantees. Instrumentation counted actual SHA-256 initializations on archive
snapshots; uncompressed chunk hashes are separate. The counters were removed
after the run.

| Phase | Archive hashes | Bytes hashed | Total | Hash time |
| --- | ---: | ---: | ---: | ---: |
| Session open | 0 | 0 | 7.94 ms | 0 |
| Store construction | 0 | 0 | 0.080 ms | 0 |
| Evaluator construction | 0 | 0 | 2.84 ms | 0 |
| First one-frame miss | 1 | 3,743,991 | 48.89 ms | 42.07 ms |
| Same frame, hit | 0 | 0 | 0.261 ms | 0 |
| Neighboring frame, miss | 0 | 0 | 7.35 ms | 0 |
| Freeze miss after first frame | 0 | 0 | 9.28 ms | 0 |
| Freeze hit | 0 | 0 | 0.431 ms | 0 |
| 20 repeated frame hits | 0 | 0 | 5.90 ms | 0 |
| Freeze miss in a fresh store | 1 | 3,743,991 | 33.89 ms | 27.35 ms |

The first request still pays the full SHA-256 cost, but repeat requests do not
rehash that store. Independently constructed stores each compute their own
fingerprint. A separate uninstrumented 100,000-frame release run passed:
open 6.91 ms, first frame 33.57 ms, subsequent freeze 6.34 ms, 40 repeated
graph evaluations 14.94 ms, and peak process RSS 180,384 KiB. RSS includes
fixture creation, uncompressed assets and saves; it is not incremental
snapshot memory. The prior 176,548 KiB measurement is a separate single run.
In-memory snapshots require memory proportional to the **entire compressed
archive**, including embedded audio, for each loaded session. The 512 MiB cap
is a per-archive bound chosen to prevent unbounded archive reads while
accommodating the current large-session fixture. It is not a process-wide or
aggregate limit: multiple loaded sessions, decoded chunks and caller-retained
results can consume more memory. Valid format files over the cap are rejected
with a deterministic size-and-limit error; applications needing larger
projects require a future bounded file-backed snapshot design. Capturing
while another process writes is not a transactional filesystem snapshot,
though the captured bytes remain immutable.

The fingerprint measurements above were taken before the 512 MiB read cap
was added. The cap bounds session/store construction but does not change the
fingerprint or evaluation path. Current tests and Clippy pass with the cap in
place; the recorded timings are measurements, not test assertions.

Reproduce the original large-session measurements (without the temporary
hash instrumentation) with:

```sh
cargo test --release --manifest-path src-tauri/Cargo.toml --no-default-features --test core_scale --no-run
# Use the test executable path printed above, one process per case:
/usr/bin/time -v <test-executable> --ignored --exact large_session_10k --nocapture
/usr/bin/time -v <test-executable> --ignored --exact large_session_100k --nocapture
```

## Correctness evidence and limitations

- Tests exercise shared ancestors across changed node and selection
  dependencies, branch checkout, undo/redo, repeated hits, zero-budget
  recomputation, and retained views after eviction. The core contains no
  analysis engine; tested misses read durable stored data, not audio.
- Keys encode dependencies, scope and source/archive identity; immutable
  compatible results can be shared across evaluators and branches. The LRU
  budget is an estimate, not a hard bound on actual process memory; callers
  may retain evicted results and the analysis store's chunk cache is separate.
- Cache identity includes SHA-256 of all captured archive bytes. Same-size,
  same-mtime corruption leaves an existing snapshot unchanged; after reload,
  a valid ZIP containing a corrupt chunk misses the old cache and fails chunk
  verification. Tests also cover replacement, resident chunks, save from the
  snapshot, manifest changes and same-size, same-mtime changes with otherwise
  identical evaluation dependencies. Branch and revision reuse, undo/redo and
  save/reload equality are tested.
- Metadata alone cannot prove content identity, and a manifest or declared
  chunk digest alone cannot detect an unverified mutation of stored bytes.
  Full-archive hashing catches content changes including manifest changes,
  at the cost of conservative invalidation even for unrelated archive data.
  Byte-identical archive snapshots can reuse results, irrespective of path.
  Matching digests assume SHA-256 collision resistance; hashes provide
  integrity comparisons, not source authentication. No runtime detection of
  changes after capture is provided; filesystem writes during capture are not
  synchronized or comprehensively tested.
- Replacing linked audio with different bytes is detected by explicit source
  inspection. Cached spectral results remain valid because they derive from
  the durable analysis, not the current audio file. Relinking changes source
  metadata in the key; it does not regenerate analysis.
- There is no in-flight work deduplication, cancellation, global memory
  budget or backpressure. Dependency key serialization and linear LRU work
  grow with graph/chunk metadata. Captured-selection resolution may search
  all chunks; an explicitly whole-view request materializes the full view.
  Concurrency, substantially larger graph depths and hostile workloads are
  not established by this single-threaded measurement.

## Native Windows verification (2026-12-07)

The full no-default-features Rust suite passed on native Windows: 136 passed,
3 ignored, 0 failed. This includes snapshot immutability, reload-after-
mutation, same-size/same-mtime archive mutation and cache identity tests.
The source-link suite passed all 12 tests, including digest-checked relink
and save/reload persistence. Strict all-target no-default-features Clippy
passed with `-D warnings`.

The snapshot fingerprint is initialized through `OnceLock`; the
`snapshot_fingerprint_is_retained_when_chunk_cache_is_cleared` test passed
and verifies the identity is retained across cache clearing. Cache-hit and
reload-after-mutation tests also passed on Windows. The direct hash-count
and timing measurements above were historical Linux instrumentation, not
repeated on Windows; current Windows evidence is the implementation's
one-time fingerprint mechanism and passing regression tests, not a new
platform-specific performance measurement.

## Native Apple Silicon macOS verification (2026-12-07)

Environment: macOS 27.2.1 arm64, rustc/Cargo 1.99.0, target
`aarch64-apple-darwin`. The no-default-features suite passed with 135 passed,
3 ignored and 0 failed; the native `source_links` suite passed all 11 tests.
Strict all-target no-default-features Clippy passed with `-D warnings`.

The core run passed regression tests for immutable snapshots, cached
same-size/same-mtime corruption, reload rejection, snapshot replacement, and
content-based cache identity independent of file size or modification time.
In particular,
`cached_snapshot_survives_same_size_corruption_and_reload_rejects_it`,
`cached_chunk_survives_same_size_corruption_and_reload_rejects_it`,
`scoped_snapshot_survives_replacement_and_reload_rejects_it`, and
`new_snapshot_uses_archive_content_not_size_or_mtime_for_cache_identity`
passed. The suite also passed tests showing loaded snapshots remain usable
after archive removal and snapshot assets can still be saved after on-disk
archive changes. A reload rejects changed/corrupt archives rather than
silently using the earlier cache identity.

The source-link tests passed digest-verified relinking and save/reload
persistence. These results verify current snapshot immutability and reload
semantics on native macOS; they are correctness checks, not new performance
measurements. The historical Linux timings above remain platform-specific
observations.
