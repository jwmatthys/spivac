# Development Guide

## Setup

### Prerequisites
- Rust 1.70+ ([rustup.rs](https://rustup.rs/))
- Node.js 18+ ([nodejs.org](https://nodejs.org/))
- Git

### macOS Additional Requirements
```bash
brew install create-dmg
```

### Linux Additional Requirements
```bash
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libssl-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev
```

### Windows
- Visual Studio 2019+ with C++ build tools
- WebView2 runtime (usually pre-installed)

---

## First Run

```bash
# Clone the repo
git clone https://github.com/jwmatthys/spivac.git
cd spivac

# Install npm dependencies
npm install

# Run in dev mode (with hot reload)
npm run dev

# In another terminal, the app will appear in a window
```

---

## Project Layout

```
spivac/
├── src/                         # React frontend
│   ├── components/              # React components
│   ├── utils/                   # Utility functions
│   ├── App.tsx                  # Main component
│   └── main.tsx                 # Entry point
├── src-tauri/                   # Rust backend
│   ├── src/
│   │   ├── analysis/            # FFT analysis engine
│   │   ├── transform/           # Frequency transformations
│   │   ├── io/                  # File import/export
│   │   ├── audio/               # Audio playback
│   │   └── main.rs              # Tauri entry point
│   ├── Cargo.toml               # Rust dependencies
│   └── tauri.conf.json          # Tauri config
├── docs/                        # Documentation
├── .github/workflows/           # CI/CD
├── package.json                 # Node dependencies
└── vite.config.ts               # Vite config
```

---

## Development Workflow

### Starting Dev Server
```bash
npm run dev
```

This will:
1. Start Vite dev server (http://localhost:5173)
2. Watch Rust source for changes
3. Recompile backend on Rust file changes
4. Hot-reload frontend on React file changes

### Building for Release
```bash
npm run build
```

Creates optimized binaries for your current platform in `src-tauri/target/release/`.

---

## Rust Development

### Project Structure
```
src-tauri/src/
├── main.rs              # Tauri setup, command handlers
├── analysis/mod.rs      # Spectral analysis (data models, FFT wrapper)
├── transform/mod.rs     # Frequency transformations (multiply, add, pivot)
├── io/mod.rs            # File import/export (SPEAR, SpIVAC formats)
└── audio/mod.rs         # Audio playback (CPAL synthesis)
```

### Common Tasks

**Add a new Tauri command**:
1. Write function in appropriate module
2. Add `#[tauri::command]` attribute
3. Add to `invoke_handler!()` in `main.rs`

Example:
```rust
// In src-tauri/src/transform/mod.rs
#[tauri::command]
pub fn my_new_function(input: String) -> Result<String, String> {
    Ok(format!("Got: {}", input))
}

// In src-tauri/src/main.rs
.invoke_handler(tauri::generate_handler![
    my_new_function,  // Add here
])
```

**Run Rust tests**:
```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

**Run Rust linter**:
```bash
cargo clippy --manifest-path src-tauri/Cargo.toml
```

**Format Rust code**:
```bash
cargo fmt --manifest-path src-tauri/Cargo.toml
```

---

## React Development

### Project Structure
```
src/
├── components/          # Reusable React components
├── utils/              # Non-component functions
├── state/              # State management (if using Redux, Zustand, etc.)
├── App.tsx             # Root component
└── main.tsx            # React DOM entry point
```

### Common Tasks

**Add a new component**:
```typescript
// src/components/MyComponent.tsx
import React from 'react';

interface Props {
  title: string;
}

export const MyComponent: React.FC<Props> = ({ title }) => {
  return <div>{title}</div>;
};
```

**Call a Rust command from React**:
```typescript
import { invoke } from '@tauri-apps/api/core';

async function analyzeFile() {
  try {
    const result = await invoke<string>('analyze_file', {
      path: '/path/to/file.wav',
    });
    console.log(result);
  } catch (error) {
    console.error(error);
  }
}
```

**Listen for events from Rust**:
```typescript
import { listen } from '@tauri-apps/api/event';

listen('analysis-progress', (event) => {
  console.log('Progress:', event.payload);
});
```

---

## Testing

### Rust Unit Tests
```bash
# Run all tests
cargo test --manifest-path src-tauri/Cargo.toml

# Run specific test
cargo test --manifest-path src-tauri/Cargo.toml transform::tests::test_freq_to_midi

# Run with output
cargo test --manifest-path src-tauri/Cargo.toml -- --nocapture
```

### React Testing
```bash
# Not yet configured, but recommended:
npm install --save-dev @testing-library/react @testing-library/jest-dom vitest
```

---

## Debugging

### Rust Debugging
```bash
# Log from Rust
log::info!("Debug message: {}", value);
log::warn!("Warning");
log::error!("Error");

# View logs in dev console
# Set RUST_LOG environment variable:
RUST_LOG=debug npm run dev
```

### React Debugging
1. Open browser DevTools (usually F12 or Cmd+Option+I)
2. Use `console.log()` statements
3. Use React DevTools browser extension
4. VS Code debugger: Install "Debugger for Chrome"

### App Debugging
1. Logs are written to:
   - **Linux**: `~/.config/spivac/logs/`
   - **macOS**: `~/Library/Logs/com.spivac.app/`
   - **Windows**: `%APPDATA%\spivac\logs\`

---

## Building Installers

### Create Installers for Current Platform
```bash
npm run build
```

Output locations:
- **Linux**: `src-tauri/target/release/bundle/appimage/` (AppImage and deb)
- **macOS**: `src-tauri/target/release/bundle/dmg/` (DMG)
- **Windows**: `src-tauri/target/release/bundle/nsis/` (MSI)

### Cross-Platform CI/CD
Installers for all platforms are built automatically on GitHub Actions when you push tags:
```bash
git tag v0.2.0
git push --tags
```

---

## Common Issues & Solutions

### "Command not found: cargo"
```bash
# Add Rust to PATH
source $HOME/.cargo/env
```

### "Cannot find webkit2gtk"
```bash
# Linux: install dev dependencies
sudo apt-get install libwebkit2gtk-4.1-dev libssl-dev libgtk-3-dev
```

### "Port 5173 already in use"
```bash
# Kill existing process or use different port
npm run dev -- --port 5174
```

### "Tauri build fails on Windows"
Make sure Visual Studio C++ build tools are installed, not just the IDE.

### "React not hot-reloading"
1. Clear `node_modules/` and `dist/`
2. Run `npm install`
3. Restart `npm run dev`

---

## Git Workflow

### Feature Branch Workflow
```bash
# Start a new feature
git checkout -b feature/my-feature
# ... make changes ...
git add .
git commit -m "Add my feature"

# Push to GitHub
git push -u origin feature/my-feature

# Create Pull Request on GitHub

# After review and merge to main:
git checkout main
git pull
```

### Creating a Release
```bash
# Update version numbers
# In src-tauri/Cargo.toml:
#   version = "0.2.0"
# In package.json:
#   "version": "0.2.0"

git add .
git commit -m "Bump version to 0.2.0"
git tag v0.2.0
git push origin main --tags

# GitHub Actions will automatically build and release!
```

---

## Performance Optimization

### React
- Use `React.memo()` for expensive components
- Use `useCallback()` for stable function references
- Profile with Chrome DevTools Performance tab
- Use React DevTools Profiler

### Rust
- Use `cargo build --release` for optimized builds
- Profile with `cargo flamegraph`
- Use `criterion` for benchmarks
- Check output of `cargo clippy`

---

## Documentation

- [Tauri Documentation](https://tauri.app/)
- [React Documentation](https://react.dev/)
- [Rust Book](https://doc.rust-lang.org/book/)
- Architecture Analysis: [01-ARCHITECTURE-ANALYSIS.md](./01-ARCHITECTURE-ANALYSIS.md)
- Migration Guide: [02-MIGRATION-GUIDE.md](./02-MIGRATION-GUIDE.md)

---

## Getting Help

1. Check existing GitHub issues
2. Search Tauri Discord: https://discord.gg/tauri
3. Post in Tauri Discussions: https://github.com/tauri-apps/tauri/discussions
4. File a new issue with details about your setup and error message
