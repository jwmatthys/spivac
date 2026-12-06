# Core implementation status

## Status: incomplete

The Rust core has an initial implementation and passes its current core-only
tests. It is not yet a complete implementation of the accepted architecture
or the requested test plan. It should not be treated as ready for UI
integration.

## Modules

| Module | Current implementation |
| --- | --- |
| `domain` | Typed IDs and serializable session, analysis, selection, graph, revision, command, and playback records. |
| `session` | Format 1.0 manifest parsing and validation, ZIP save/load, duplicate JSON-key rejection, asset length/SHA-256 verification during save, and multi-chunk round trips. Nested extension fields are preserved in the tested cases. |
| `analysis` | On-demand JSONL chunk loading and verification; frame, observation and track lookup; explicit full-analysis verification. |
| `graph` | DAG construction, topological ordering, node and selection-reference validation, and cycle detection. |
| `workspace` | Transient interaction state and validated, atomic workspace commits, undo, redo, and transactions that append immutable project objects. |
| `evaluation` | Initial source, freeze, gain, filter, quantize, transpose, set-frequency and set-amplitude evaluation, with captured and live selections, scoped temporal frame evaluation and evaluator-local memoization. |
| `tests/core_integration.rs` | Persistence and evaluation without the source audio, track/observation lookup, and branch/redo history round trips. |

Analysis tracks are treated as inferred continuity, not voices or instruments.
No new analysis, FFT, playback, or UI implementation is included.

## Verification

Core-only tests:

```sh
cargo test --manifest-path src-tauri/Cargo.toml --no-default-features
```

Result: **42 passed**: 3 domain, 12 session, 5 graph, 5 workspace,
13 evaluation, and 4 integration tests. This is below the requested minimums
of 50 domain, 50 session, 50 evaluation and 25 integration tests. No
coverage percentage has been measured.

Core-only Clippy passes with `--all-targets -- -D warnings`. The default
desktop build has not been verified: the attempted build reported missing
`glib-2.0` development libraries in this environment. The default feature
still enables the desktop dependencies; `--no-default-features` tests only
the new core.

## Remaining work and unresolved questions

1. Complete and independently test format 1.0 conformance: required fields,
   extension preservation across all supported structures, references,
   corruption cases, linked sources, resource limits and multi-chunk
   invariants. Passing the documented example is not full conformance.
2. Complete bounded, scoped lazy evaluation. `evaluate_frames` requests only
   overlapping chunks for frame-local paths; freeze requests the resolved
   frame and its neighbors, extending the search for equal timestamps.
   Captured selections currently fall back to whole-input evaluation. Full
   evaluation still verifies and materializes all frames; both full and
   scoped intermediate views are retained without a memory budget.
   Scoped reads validate the chunks they touch, but full cross-chunk
   integrity requires `verify_all()`. Additional boundary and selection
   equivalence tests are needed.
3. Implement bounded, dependency-aware cache reuse and invalidation across
   immutable revisions and branches. The existing cache is local to one
   evaluator and is not the specified cross-revision cache.
4. Expand meaningful tests to the requested minimums, including diverse
   multi-chunk corruption cases, selection and transformation edge cases,
   transaction failure, branch switching, comparison slots, undo/redo and
   save/reload. Measure coverage separately and add the requested cache
   benchmarks; no performance benchmarks have been run.
5. Verify the default desktop build and cross-platform behavior on machines
   with the native Tauri prerequisites installed.

The existing core never reanalyzes audio on a cache miss. Cache eviction
therefore remains distinct from durable analysis storage, but performance
and memory behavior have not been profiled.

## Recommended next phase

Finish and validate this core foundation first, especially session
conformance, lazy graph evaluation and the required tests. Only then proceed
to the previously approved analysis and UI phases; Hungarian partial tracking
remains part of the future analysis pipeline.
