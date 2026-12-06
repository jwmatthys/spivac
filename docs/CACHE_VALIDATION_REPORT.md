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
| Create fixture | 102 ms | 867 ms |
| Save / reopen manifest | 465 ms / 2.73 ms | 4.292 s / 7.30 ms |
| Construct evaluator | 1.11 ms | 1.51 ms |
| Inspect one frame / freeze | 6.37 ms / 5.32 ms | 6.26 ms / 6.44 ms |
| Evaluate both graph outputs | 3.67 ms | 14.01 ms |
| 40 repeated evaluations | 5.74 ms | 14.76 ms |
| 10 undo + 10 redo | 46.54 ms | 53.23 ms |
| Resave | 392 ms | 4.577 s |
| Cache hits / misses / evictions | 42 / 38 / 29 | 42 / 38 / 33 |
| Final cache estimated bytes | 119,056 | 419,256 |
| Peak RSS | 23,152 KiB | 176,932 KiB |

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
- Archive path, size and modification time are not cryptographic identity.
  A test overwrote the archive in place with zero bytes of the same length
  and restored its mtime. The subsequent cached evaluation returned success
  instead of an error on Linux. The ignored regression test
  `cached_result_rejects_same_size_archive_corruption_with_restored_mtime`
  fails when explicitly run. Chunk digests are verified on reads, not each
  hit. **Additional integrity protection is required** before considering
  cache correctness complete. Metadata identity is acceptable only under an
  unenforced assumption that session archives cannot change while cached.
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
