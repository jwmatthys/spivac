# Workflow audit

## Changes and rationale

- Release publishing runs only for tags matching `v*`.
- Both workflows test the core with `--no-default-features` before desktop
  builds, independently of Tauri and native desktop dependencies. Existing
  target-specific desktop tests remain in place.
- Both workflows use consistent artifact names. The release job downloads
  them and publishes their AppImage, deb, NSIS executable and DMG files.
- Linux includes AppImage for portable distribution and deb for
  package-manager installation.

## Artifacts and platforms

Artifact names follow `spivac-{platform}-{arch}-{type}`:

| Platform | Architecture | Artifact | Release file |
| --- | --- | --- | --- |
| Linux | x86_64 | `spivac-linux-x86_64-appimage` | `*.AppImage` |
| Linux | x86_64 | `spivac-linux-x86_64-deb` | `*.deb` |
| Windows | x86_64 | `spivac-windows-x86_64-nsis` | `*.exe` |
| macOS | Apple Silicon (aarch64) | `spivac-macos-aarch64-dmg` | `*.dmg` |

Apple Silicon is the supported macOS target; Intel builds are not tested.

## Known limitations

- The workflows do not sign or notarize builds; operating systems may warn
  when users open downloaded installers.
- A release is published only after every platform build succeeds. The
  release job fails if any expected file is missing.
- Rust stable, Node LTS, and the `latest` runner images can change over time.
- GitHub-hosted macOS and Windows workflow execution still requires
  verification; local builds do not establish hosted-runner results.

## Local Apple Silicon validation

Validated on macOS 27.2.1 (arm64), rustc 1.99.0 (`b940084d7`, 2026-09-28),
Cargo 1.99.0 (`5f94df478`, 2026-08-27), Node.js 24.21.0, npm 12.2.1, with
`aarch64-apple-darwin` installed:

- `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`:
  passed: 135 passed, 3 ignored, 0 failed (138 discovered).
- `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features --test source_links`:
  passed: 11 passed, 0 failed, 0 ignored.
- `cargo clippy --manifest-path src-tauri/Cargo.toml --no-default-features --all-targets -- -D warnings`:
  passed with no warnings after installing the missing component with
  `rustup component add clippy`.
- `npm ci`: completed.
- `npm run build -- --target aarch64-apple-darwin`: succeeded; no `npx`
  fallback was needed.

The macOS core count is one below the Windows baseline of 136 passed because
the Unix build runs one `#[cfg(unix)]` source-link test while Windows runs
`windows_rejects_colon_and_backslash_in_relative_path_segments` and
`windows_rejects_non_native_and_ambiguous_absolute_paths` in its place. The
Unix-only test is `percent_encoded_colon_addresses_posix_filename`. This is a
platform-conditional test-count difference, not a missing macOS test.

The build produced
`src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/spivac_0.1.0_aarch64.dmg`
(3,906,502 bytes; 3.73 MiB). `hdiutil verify` reported a valid image. The
release executable and the mounted
`spivac.app/Contents/MacOS/spivac` both identified as Mach-O 64-bit arm64.

Observed non-failing warnings: Tauri warns that identifier
`com.spivac.app` ends in `.app`; the full app build emitted three Rust
warnings. `npm ci` reported two dependency audit advisories (one moderate,
one high) and blocked install scripts for esbuild and fsevents. No dependency
or application changes were made to address these unrelated warnings.
