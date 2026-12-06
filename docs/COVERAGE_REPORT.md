# Core coverage report

## Measurement

Linux x86_64, rustc 1.100.1 / LLVM 23.1.5, debug core-only tests, Rust
`-C instrument-coverage` and matching `llvm-profdata`/`llvm-cov`. Profiles
from the unit and integration test executables were merged. The three
manual measurements (one small cache test and two scale tests) were ignored
in the instrumented run; the scale tests were run separately in release
mode. 113 tests passed in the instrumented run.

| File/category | Lines covered | Regions covered | Functions executed |
| --- | ---: | ---: | ---: |
| Domain | 50/50 (100.00%) | 63/64 (98.44%) | 12/12 (100.00%) |
| Session | 798/921 (86.64%) | 847/1,025 (82.63%) | 102/121 (84.30%) |
| Analysis storage | 169/213 (79.34%) | 166/229 (72.49%) | 15/23 (65.22%) |
| Graph | 246/253 (97.23%) | 242/250 (96.80%) | 32/32 (100.00%) |
| Workspace | 267/294 (90.82%) | 332/365 (90.96%) | 24/29 (82.76%) |
| Evaluation engine | 519/706 (73.51%) | 524/734 (71.39%) | 49/82 (59.76%) |
| Evaluation cache | 79/97 (81.44%) | 71/95 (74.74%) | 10/13 (76.92%) |
| `core_integration.rs` test source | 273/275 (99.27%) | 315/317 (99.37%) | 15/15 (100.00%) |
| `format_conformance.rs` test source | 440/440 (100.00%) | 488/488 (100.00%) | 12/12 (100.00%) |

Integration test-source coverage measures execution of test code, **not**
independent production-code coverage. Production percentages include both
unit and integration executions, so they must not be added together. Generic
instantiations and macro-generated regions affect LLVM counts. Branch
coverage was not measured; line coverage is not proof of correct semantics.
The ignored scale test source appears as zero in the instrumented report.

The weakest production areas by measured lines are evaluation, analysis
storage and cache. Prioritize less-traveled live selections, error paths,
large and multi-layer cross-branch scenarios, source handling, resource
boundaries and independent platform tests rather than optimizing a percentage.
See [FORMAT_CONFORMANCE_REPORT.md](FORMAT_CONFORMANCE_REPORT.md) for missing
format coverage.

To reproduce, use a fresh profile directory, run the core suite with
`RUSTFLAGS="-C instrument-coverage"` and `LLVM_PROFILE_FILE` set to a unique
`%p-%m.profraw` path, merge with the compiler-matched `llvm-profdata`, then
run `llvm-cov report` with the unit and integration executables as objects.
System LLVM 21 could not read this compiler's raw profile version; the
matching `llvm-tools-preview` component was used instead. Exclude dependency
and Rust toolchain files from the per-file report.

## Numerical comparison policy

Identifiers, membership, frame indexes, graph/branch structure and persisted
references compare **exactly**. For finite computed frequencies in portable
golden tests use `abs(actual - expected) <= max(1e-12, 1e-10 * abs(expected))`;
invalid/non-finite values are errors, never tolerance matches. Same-process
recomputation of unchanged inputs after clearing cache is tested for exact
equality. Golden Hz, ratio, cents and semitone transpositions are tested with
the above tolerance. Other quantities need domain-appropriate independently
specified tolerances; this rule is not a blanket acceptance of any float.

Cross-platform execution is still required: run the same fixtures on each
supported architecture, compare numeric fields under the stated tolerance and
all discrete results exactly. Selection and quantization boundary decisions
can differ even when numbers are close; tolerance must not hide a changed
member or quantized choice. No bit-identical floating-point guarantee is made.
