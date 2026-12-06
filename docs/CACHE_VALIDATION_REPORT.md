# Cache and large-session validation

## Method and results

One release-mode run per fixture on Linux x86_64, Intel Celeron G5900T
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
CPU and I/O scale with archive size and repeated key checks; whole-timeline
iteration can hash the archive once or more per chunk. This is a substantial
scalability cost, especially for less-compressible or embedded audio assets.
No optimization may restore metadata-only trust.

Reproduce with:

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
- Cache identity now includes SHA-256 over all archive bytes as well as the
  canonical path, length and modification time. The old regression now passes
  as a normal test: same-length, same-mtime corruption misses the cache and
  returns an error. Separate tests cover a same-metadata replacement for a
  scoped view, the resident chunk cache, and a valid manifest-only mutation.
  An already-loaded `Session` remains an in-memory snapshot; reload it to
  adopt changed manifest behavior. Unchanged branch and revision dependencies
  still share entries; undo/redo reuse and save/reload equality are tested.
- Metadata alone cannot prove content identity, and a manifest or declared
  chunk digest alone cannot detect an unverified mutation of stored bytes.
  Full-archive hashing catches content changes including manifest changes,
  at the cost of conservative invalidation even for unrelated archive data.
  Replacing a file with byte-identical content and the same path, size and
  mtime can reuse the old result; the tested replacement changes content.
  Matching digests assume SHA-256 collision resistance; hashes provide
  integrity comparisons, not source authentication. Reads and publication
  are checked against fingerprints, but a mutable filesystem is not a
  transactional snapshot: simultaneous adversarial rewrites or replacement
  during an access are not comprehensively synchronized or tested.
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
