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
- macOS and Windows workflow execution requires verification on GitHub-hosted
  runners; local Linux validation does not establish their build results.
