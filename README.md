# SPIVAC - Spectral Information Visual Aid for Composers

Modern Rust + React desktop application for real-time audio spectral analysis and harmonic manipulation.

## Overview

SPIVAC is a complete rewrite of the original Processing/Pure Data application, bringing spectral analysis and manipulation into a single, modern cross-platform desktop application.

**Features:**
- Load audio files and perform FFT-based spectral analysis
- Extract and display harmonic partials
- Manipulate frequencies using mathematical transformations
- View frequencies in multiple formats (Hz / MIDI / Note names)
- Real-time synthesis playback
- Export and re-import analysis results for iterative refinement

## Quick Start

### Installation

1. **Prerequisites**: Node.js 18+, Rust 1.70+
2. **Clone & install**:
   ```bash
   git clone https://github.com/jwmatthys/spivac.git
   cd spivac
   npm install
   ```
3. **Run dev server**:
   ```bash
   npm run dev
   ```

### Build Release

```bash
npm run build
```

Creates platform-specific installers in `src-tauri/target/release/bundle/`.

## Technology Stack

| Component | Technology | Why |
|-----------|-----------|-----|
| **Desktop Framework** | Tauri 2.0 | Small binaries, Rust backend, cross-platform |
| **Frontend** | React 18 + TypeScript | Responsive UI, component ecosystem |
| **Backend** | Rust | Performance, type safety, FFI to C libraries |
| **Build Tool** | Vite | Fast dev server, optimized builds |
| **CI/CD** | GitHub Actions | Automated cross-platform builds |

## Supported Platforms

- **Windows** (NSIS installer)
- **macOS** (ARM64, DMG installer)
- **Linux** (AppImage, deb package)

## Project Structure

```
spivac/
├── src-tauri/              # Rust backend
│   ├── src/
│   │   ├── analysis/       # FFT analysis engine
│   │   ├── transform/      # Frequency transformations
│   │   ├── io/             # File import/export
│   │   └── audio/          # Audio playback
│   └── Cargo.toml
├── src/                    # React frontend
│   ├── components/         # UI components
│   └── App.tsx
├── docs/                   # Documentation
│   ├── 01-ARCHITECTURE-ANALYSIS.md
│   ├── 02-MIGRATION-GUIDE.md
│   └── 03-DEVELOPMENT-GUIDE.md
└── .github/workflows/      # CI/CD
```

## Documentation

- **[Quick Start](./docs/00-PHASE1-SETUP.md)** - Setup and overview
- **[Architecture Analysis](./docs/01-ARCHITECTURE-ANALYSIS.md)** - Detailed technical analysis
- **[Migration Guide](./docs/02-MIGRATION-GUIDE.md)** - Four-phase implementation roadmap
- **[Development Guide](./docs/03-DEVELOPMENT-GUIDE.md)** - Development workflow

## Development

### Add a Rust command

```rust
// In src-tauri/src/transform/mod.rs
#[tauri::command]
pub fn my_function(input: String) -> String {
    format!("Got: {}", input)
}

// In src-tauri/src/main.rs - add to invoke_handler!
```

### Call from React

```typescript
import { invoke } from '@tauri-apps/api/core';

const result = await invoke('my_function', { input: 'hello' });
```

### Test

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## Keyboard Shortcuts (Coming)

| Key | Action |
|-----|--------|
| **h** | Help |
| **s** | Sound on/off |
| **SPACE** | Cycle display mode |
| **t** | Snap to temperament |
| **p** | Set pivot frequency |
| **r** | Reset transformations |
| **LEFT/RIGHT** | Navigate frames |
| **x** | Export |
| **q** | Quit |

## File Formats

### Import
- Sigmund/SPEAR (.txt)
- SpIVAC (.txt)
- Pure Data (pd-spivac)

### Export
- SpIVAC format (.txt)

## Releases

Automatic releases are created on GitHub when you push a git tag:

```bash
git tag v0.2.0
git push origin main --tags
```

GitHub Actions will build and release for all platforms.

## Original Application

The original Processing code is preserved in [spivac2018/](./spivac2018/).

## License

[To be determined]

## Development Roadmap

- **Phase 1** ✅ - Project setup, core data models, file parsing
- **Phase 2** - Visualization (spectral display, timeline)
- **Phase 3** - Interactivity (audio synthesis, partial editing)
- **Phase 4** - Polish (export, sessions, installers)

See [Migration Guide](./docs/02-MIGRATION-GUIDE.md) for details.

## Contributing

1. Fork the repository
2. Create a feature branch
3. Submit a pull request

## Support

- File an issue on GitHub
- Check [Development Guide](./docs/03-DEVELOPMENT-GUIDE.md) for FAQ
- Review the [Architecture Analysis](./docs/01-ARCHITECTURE-ANALYSIS.md) for technical details

