# Repository Hygiene Audit

Audit date: 2026-12-07

## Summary

- The worktree had one pre-existing documentation modification:
  `docs/WORKFLOW_AUDIT.md`. It records the preceding local macOS validation
  and is not generated output.
- At the start of the audit, no non-ignored untracked files were present.
  Removing the `Cargo.lock` ignore rule below now exposes
  `src-tauri/Cargo.lock` as an untracked dependency lockfile.
- `.git/info/exclude` contains only Git's default commented examples.
- `src-tauri/target/` contains 2,682 tracked build files totaling 1,008,070,516
  bytes (about 961.4 MiB). This is the primary repository hygiene issue.
- The generated macOS DMG is in the ignored `src-tauri/target/` tree.
- `node_modules/` and the three files under `dist/` are ignored build/install
  outputs as expected.

## Currently tracked generated files

All 2,682 tracked generated files are below `src-tauri/target/`:

- `src-tauri/target/.rustc_info.json`
- `src-tauri/target/CACHEDIR.TAG`
- `src-tauri/target/debug/.cargo-artifact-lock`
- `src-tauri/target/debug/.cargo-build-lock`
- `src-tauri/target/debug/.cargo-lock`
- 1,266 files in `src-tauri/target/debug/build/`
- 1,411 files in `src-tauri/target/debug/incremental/`

The tree contains compiled Rust libraries, metadata, object files, test
binaries, fingerprints, dependency graphs, and compiler caches. Examples of
large tracked build outputs include `spivac` test binaries of approximately
39–43 MiB each, `libspivac` at approximately 31 MiB, and an incremental
`dep-graph.bin` at approximately 33 MiB. The full tracked path inventory is
available with `git ls-files src-tauri/target`.

These are generated artifacts and should not be tracked. They are currently
tracked despite the existing root-only `/target` ignore rule.

## Untracked or ignored generated files

Ignored generated content present:

- `node_modules/`: 2,460 files from `npm ci`.
- `dist/`: three Vite output files.
- `src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/spivac_0.1.0_aarch64.dmg`:
  the locally built macOS installer; covered by the target-directory ignore.

Before this audit, `src-tauri/Cargo.lock` was ignored by the broad `Cargo.lock`
rule. It is dependency-resolution input for this application, not throwaway
compiler output, and should be tracked for reproducible Rust dependency
resolution. The rule has been removed; the lockfile is now visible to Git.

## Generated files not found

No tracked or untracked `.profraw`, `.profdata`, `.dSYM`, `.AppleDouble`,
`.Spotlight-V100`, `.Trashes`, or `.DS_Store` outputs were found. There are no
coverage or benchmark output directories in the tracked tree. The tracked
`docs/COVERAGE_REPORT.md` is documentation and should remain tracked.

## Files and directories to keep tracked

- Application source, tests, fixtures, and format/conformance data.
- `package-lock.json` and `src-tauri/Cargo.toml`.
- `src-tauri/Cargo.lock` (currently ignored; add it to Git after reviewing
  the dependency changes).
- `src-tauri/gen/schemas/acl-manifests.json`,
  `src-tauri/gen/schemas/capabilities.json`,
  `src-tauri/gen/schemas/desktop-schema.json`, and
  `src-tauri/gen/schemas/linux-schema.json`. These are Tauri configuration and
  editor/schema support files, not transient compilation output.
- Documentation, including `docs/COVERAGE_REPORT.md` and the modified
  `docs/WORKFLOW_AUDIT.md`.
- The existing Processing-era media/icon assets. The largest tracked file
  outside the Rust target tree is `spivac2018/spivac2018/data/sketch.icns`
  (883,184 bytes); it is an application asset, not a build cache.

## Recommended ignore policy

The `.gitignore` changes in this audit:

- Ignore the actual Rust build directories `/target/` and
  `/src-tauri/target/`, including `.rustc_info.json` and all generated
  platform bundles.
- Ignore LLVM profiling outputs by their specific `.profraw` and `.profdata`
  suffixes.
- Scope Vite's `dist` and `.vite` outputs to the repository root.
- Ignore common macOS metadata directories.
- Remove broad installer-extension rules so intentionally committed release
  assets outside build directories are not silently hidden; generated PDBs
  are covered by the Rust target-directory rule.
- Stop ignoring `Cargo.lock`; the application lockfile should be tracked.

No broad `build/`, `coverage/`, `.cache/`, or `src-tauri/gen/` rule is
recommended: these paths may contain source, test data, reports, or project
configuration.

## Exact Git commands to untrack existing artifacts

No tracked files were removed by this audit. After reviewing the staged
deletions, use:

```bash
git rm -r --cached -- src-tauri/target
git add .gitignore REPOSITORY_HYGIENE_AUDIT.md src-tauri/Cargo.lock
git status --short
```

`git rm --cached` removes the Rust target tree from the Git index but leaves
the local build files in place. The ignore rule then prevents subsequent
builds from re-adding them. Adding `src-tauri/Cargo.lock` records the
reproducible dependency lockfile after removing its ignore rule.
