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

Validated on macOS 27.2.1 (arm64), Rust 1.99.0, and Node.js 24.21.0:

- `cargo test --manifest-path src-tauri/Cargo.toml --no-default-features`:
  passed (135 tests; 3 measurement tests ignored).
- `cargo test --manifest-path src-tauri/Cargo.toml --target aarch64-apple-darwin`:
  passed.
- `npm ci`: completed.
- `npm run build -- --target aarch64-apple-darwin`: completed and produced
  `spivac_0.1.0_aarch64.dmg` (3.73 MiB).
- `hdiutil verify` reported a valid disk image; the packaged executable is
  Mach-O arm64.

The local build emitted a Tauri warning because the bundle identifier ends
with `.app`, and Rust emitted three compiler warnings. `npm ci` also reported
two dependency audit advisories (one moderate, one high). These were not
changed as part of this platform validation.
