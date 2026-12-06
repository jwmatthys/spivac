# Tauri Commands Reference

## Available Rust → Frontend Commands

All commands return `Promise<T>` in React and can be called via `invoke()`.

### Analysis Commands

#### `analyze_file(path: string): Promise<Analysis>`
Analyze an audio file and extract spectral information.

**Parameters:**
- `path` - File path to audio file

**Returns:**
```typescript
{
  frames: AnalysisFrame[],
  sample_rate: number,
  duration_seconds: number,
  metadata: {
    source_file: string,
    analysis_date: string,
    algorithm: string,
    parameters: {
      fft_size: number,
      hop_size: number,
      min_frequency: number,
      max_frequency: number,
      num_partials: number,
    }
  }
}
```

#### `get_analysis_info(analysis: Analysis): Promise<string>`
Get human-readable info about analysis.

### Transform Commands

#### `transform_frequency(freq: f32, pivot: f32, add_hz: f32, mult_ratio: f32, exponent: f32): Promise<f32>`
Apply mathematical transformation to frequency.

**Example:**
```typescript
const transformed = await invoke('transform_frequency', {
  freq: 440,
  pivot: 0,
  add_hz: 0,
  mult_ratio: 2.0,  // Double frequency
  exponent: 1.0,
});
// Result: 880
```

#### `freq_to_midi(freq: f32): Promise<f32>`
Convert Hz to MIDI key number (0-127).

**Example:**
```typescript
const midi = await invoke('freq_to_midi', { freq: 440 });
// Result: 69
```

#### `midi_to_freq(midi: f32): Promise<f32>`
Convert MIDI key number to Hz.

**Example:**
```typescript
const freq = await invoke('midi_to_freq', { midi: 69 });
// Result: 440
```

#### `freq_to_note_name(freq: f32): Promise<[string, number, number]>`
Convert frequency to note name, octave, and cents.

**Returns:** `[noteName, octave, cents]`

**Example:**
```typescript
const [note, octave, cents] = await invoke('freq_to_note_name', { freq: 440 });
// Result: ["A", 4, 0]
```

#### `scale_frequency_log(freq: f32): Promise<f32>`
Get logarithmic scale value for frequency display.

### File I/O Commands

#### `import_legacy_file(options: ImportOptions): Promise<Analysis>`
Import analysis from legacy file formats.

**Parameters:**
```typescript
{
  path: string;           // File path
  num_partials?: number;  // Optional partial limit
}
```

**Supported formats:**
- Sigmund/SPEAR (.txt)
- SpIVAC (.txt)
- Pure Data (pd-spivac)

**Example:**
```typescript
const analysis = await invoke('import_legacy_file', {
  path: '/path/to/analysis.txt',
  num_partials: 30,
});
```

#### `export_analysis(options: ExportOptions): Promise<string>`
Export analysis in SpIVAC format.

**Parameters:**
```typescript
{
  analysis_data: Array<{
    timestamp: number,
    transformed_frequencies: number[],
    amplitudes: number[],
    parameters: {
      pivot: number,
      add_hz: number,
      mult_ratio: number,
      exponent: number,
    }
  }>,
  output_path: string,
}
```

### Audio Commands

#### `start_playback(options: PlaybackOptions): Promise<string>`
Start audio playback with given frequencies and amplitudes.

**Parameters:**
```typescript
{
  frequencies: number[],  // Hz values
  amplitudes: number[],   // 0.0-1.0 normalized
}
```

#### `stop_playback(): Promise<string>`
Stop current audio playback.

---

## Usage Examples in React

### Basic Frequency Conversion

```typescript
import { invoke } from '@tauri-apps/api/core';

async function convertFrequency() {
  try {
    // Hz to MIDI
    const midi = await invoke<number>('freq_to_midi', { freq: 440 });
    console.log('MIDI:', midi); // 69
    
    // MIDI to Hz
    const freq = await invoke<number>('midi_to_freq', { midi: 69 });
    console.log('Freq:', freq); // 440
    
    // Hz to note name
    const [note, octave, cents] = await invoke<[string, number, number]>(
      'freq_to_note_name',
      { freq: 440 }
    );
    console.log(`Note: ${note}${octave} (${cents.toFixed(2)} cents)`);
    // Note: A4 (0.00 cents)
  } catch (error) {
    console.error('Error:', error);
  }
}
```

### Transform Frequencies

```typescript
async function transposeTones() {
  const baseFreq = 440; // A4
  
  // Multiply by 1.5 (perfect fifth)
  const transformed = await invoke<number>('transform_frequency', {
    freq: baseFreq,
    pivot: 0,
    add_hz: 0,
    mult_ratio: 1.5,
    exponent: 1.0,
  });
  
  const midi = await invoke<number>('freq_to_midi', { freq: transformed });
  console.log('Transformed MIDI:', midi); // 76 (E5)
}
```

### Load and Parse Legacy File

```typescript
async function loadAnalysis() {
  try {
    const analysis = await invoke<Analysis>('import_legacy_file', {
      path: '/path/to/spivac_analysis.txt',
      num_partials: 30,
    });
    
    console.log(`Loaded ${analysis.frames.length} frames`);
    console.log(`Duration: ${analysis.duration_seconds}s`);
    
    // Get first frame's partials
    const firstFrame = analysis.frames[0];
    console.log(`Partials in frame 0: ${firstFrame.partials.length}`);
    
    firstFrame.partials.forEach((partial, i) => {
      console.log(
        `  Partial ${i}: ${partial.frequency_hz.toFixed(2)} Hz, ` +
        `${partial.amplitude.toFixed(4)} amp`
      );
    });
  } catch (error) {
    console.error('Failed to load:', error);
  }
}
```

### Export Results

```typescript
async function saveTransformations(
  analysis: Analysis,
  transformParams: TransformParams
) {
  const exportFrames = analysis.frames.map((frame) => ({
    timestamp: frame.timestamp_seconds,
    transformed_frequencies: frame.partials.map((p) =>
      invoke<number>('transform_frequency', {
        freq: p.frequency_hz,
        pivot: transformParams.pivot,
        add_hz: transformParams.add_hz,
        mult_ratio: transformParams.mult_ratio,
        exponent: transformParams.exponent,
      })
    ),
    amplitudes: frame.partials.map((p) => p.amplitude),
    parameters: transformParams,
  }));

  const result = await invoke<string>('export_analysis', {
    analysis_data: exportFrames,
    output_path: '/path/to/export.txt',
  });
  
  console.log(result); // "Exported to /path/to/export.txt"
}
```

### Real-time Playback

```typescript
async function playFrame(frame: AnalysisFrame) {
  try {
    await invoke('start_playback', {
      frequencies: frame.partials.map((p) => p.frequency_hz),
      amplitudes: frame.partials.map((p) => p.amplitude),
    });
  } catch (error) {
    console.error('Playback error:', error);
  }
}

async function stopPlayback() {
  await invoke('stop_playback');
}
```

---

## TypeScript Interfaces

```typescript
interface Analysis {
  frames: AnalysisFrame[];
  sample_rate: number;
  duration_seconds: number;
  metadata: AnalysisMetadata;
}

interface AnalysisFrame {
  timestamp_seconds: number;
  sample_index: number;
  partials: Partial[];
  total_energy: number;
}

interface Partial {
  frequency_hz: number;
  amplitude: number;
  phase_radians?: number;
  confidence: number;
  partial_number?: number;
}

interface AnalysisMetadata {
  source_file: string;
  analysis_date: string;
  algorithm: string;
  parameters: AnalysisParameters;
}

interface AnalysisParameters {
  fft_size: number;
  hop_size: number;
  min_frequency: number;
  max_frequency: number;
  num_partials: number;
}

interface ImportOptions {
  path: string;
  num_partials?: number;
}

interface ExportFrame {
  timestamp: number;
  transformed_frequencies: number[];
  amplitudes: number[];
  parameters: TransformParams;
}

interface TransformParams {
  pivot: number;
  add_hz: number;
  mult_ratio: number;
  exponent: number;
}

interface PlaybackOptions {
  frequencies: number[];
  amplitudes: number[];
}
```

---

## Error Handling

All commands return `Promise<T>` and may throw errors. Always use try/catch:

```typescript
try {
  const result = await invoke('some_command', { param: value });
  // Handle success
} catch (error) {
  if (typeof error === 'string') {
    console.error('Command error:', error);
  } else {
    console.error('Unexpected error:', error);
  }
}
```

Common errors:
- File not found
- Invalid file format
- Parsing errors
- Out of range values

---

## Performance Notes

- Transform commands are fast (<1ms per frequency)
- File import is async (can process large files without blocking UI)
- Audio playback is non-blocking
- Use React's `useCallback` to memoize invoke calls

---

## Adding New Commands

To add a new Rust function as a command:

1. **In src-tauri/src/module/mod.rs:**
```rust
#[tauri::command]
pub fn my_new_function(param: String) -> Result<String, String> {
    Ok(format!("Got: {}", param))
}
```

2. **In src-tauri/src/main.rs:**
```rust
.invoke_handler(tauri::generate_handler![
    my_new_function,  // Add here
])
```

3. **In React:**
```typescript
const result = await invoke<string>('my_new_function', { param: 'value' });
```

---

Generated: January 2025
SPIVAC Tauri Command Reference
