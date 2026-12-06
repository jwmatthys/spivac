# SPIVAC Domain Model

## Philosophy

SPIVAC is not a re-implementation of legacy software. It is a **modern spectral composition environment** designed to enable musicians and composers to:

1. Analyze audio (or receive spectral data) to understand harmonic structure
2. Select and manipulate spectral regions musically
3. Transform partials through compositional operations
4. Compose with the results through iterative refinement
5. Maintain a clear musical project history (undo/redo)
6. Export composed spectral data for use in synthesis and production

The domain model is designed first; UI and analysis pipelines are secondary.

**Phase 2 clarification:** Hungarian tracking and time-indexed trajectories are
foundational. They represent inferred links between observations, not musical
objects or guaranteed voices. See
[the tracking contract](PHASE2_ARCHITECTURE_REVISION.md#tracking-contract)
for identity, gaps, and backend independence. The structures below are design
sketches, not finalized implementation contracts.

---

## Core Abstractions

### 1. AudioSource

**Purpose**: Represent the input data source—where analysis will come from.

```rust
pub struct AudioSource {
    pub id: SourceId,
    pub name: String,
    pub kind: SourceKind,
    pub sample_rate: u32,
    pub duration_seconds: f32,
    pub metadata: SourceMetadata,
}

pub enum SourceKind {
    AudioFile(PathBuf),          // Load from .wav, .flac, etc.
    ImportedAnalysis(PathBuf),   // Load from Sigmund/SPEAR/SpIVAC file
    LiveInput,                    // Real-time audio stream (future)
    Synthesized {                 // Generated from partials (future)
        composition_id: CompositionId,
    },
}

pub struct SourceMetadata {
    pub created_at: DateTime,
    pub analyzed_at: Option<DateTime>,
    pub note: String,            // User annotation
}
```

**Rationale**:
- Separates source identity from analysis results (many analyses from one source)
- Supports multiple input methods (files, real-time, previous exports)
- Enables session persistence and project management
- `SourceId` allows referencing audio independently from its analysis

---

### 2. Analysis

**Purpose**: The output of spectral analysis—the raw decomposition of audio into time-frequency components.

```rust
pub struct Analysis {
    pub id: AnalysisId,
    pub source_id: SourceId,
    pub parameters: AnalysisParameters,
    pub frames: Vec<SpectralFrame>,
    pub tracks: Vec<PartialTrack>,
    pub metadata: AnalysisMetadata,
}

pub struct PartialTrack {
    pub id: TrackId,
    pub observations: Vec<ObservationRef>, // Frame and partial references, in time order
}

pub struct SpectralFrame {
    pub frame_index: usize,
    pub timestamp_seconds: f32,
    pub sample_index: usize,
    pub partials: Vec<Partial>,
    pub total_energy: f32,
}

pub struct AnalysisParameters {
    pub fft_size: usize,
    pub hop_size: usize,
    pub window: WindowFunction,
    pub min_frequency: f32,
    pub max_frequency: f32,
    pub target_partials: usize,
}

pub struct AnalysisMetadata {
    pub algorithm: String,
    pub algorithm_version: String,
    pub analysis_date: DateTime,
    pub total_duration: f32,
    pub num_frames: usize,
}
```

**Rationale**:
- Analysis is immutable and cacheable (never modified after creation)
- Separate from transformations (source of truth)
- Multiple analyses can reference the same audio
- Parameters are stored (enables reproducibility and re-analysis)
- `AnalysisId` allows referencing analysis independently
- Track identities persist within the saved analysis; trajectories reference
  observations and preserve actual timestamps and gaps

---

### 3. Partial

**Purpose**: A single harmonic component with its properties across the analysis.

```rust
pub struct Partial {
    pub partial_id: PartialId,
    pub analysis_id: AnalysisId,
    
    // Current frame data
    pub frequency_hz: f32,
    pub amplitude: f32,           // 0.0-1.0
    pub phase_radians: Option<f32>,

    // Phase 2 tracking assigns detected observations to tracks
    pub track_id: Option<TrackId>,  // Optional for other sources/backends
    pub vibrato: Option<Vibrato>,
    pub onset_time: Option<f32>,
    pub decay_rate: Option<f32>,
}

pub struct Vibrato {
    pub rate_hz: f32,
    pub depth_cents: f32,
}
```

**Rationale**:
- Each partial is independently addressable
- Separates amplitude from frequency (composition often manipulates each separately)
- Phase information available for future applications (spectral morphing, granular synthesis)
- Track ID enables following partials across frames (important for gestural composition)
- Optional vibrato/onset/decay support future expressive controls

---

### 4. SpectralRegion

**Purpose**: A musically meaningful grouping of partials—may cross time, frequency, or analysis boundaries.

```rust
pub struct SpectralRegion {
    pub region_id: RegionId,
    pub name: String,
    pub selection: RegionSelector,
    pub color: RGBA,              // For visualization
    pub locked: bool,             // Prevent accidental modification
}

pub enum RegionSelector {
    // Static selections
    ByFrequencyRange {
        min_hz: f32,
        max_hz: f32,
    },
    ByPartialRange {
        analysis_id: AnalysisId,
        frame_index: usize,
        min_partial_index: usize,
        max_partial_index: usize,
    },
    ByTimeRange {
        analysis_id: AnalysisId,
        start_frame: usize,
        end_frame: usize,
    },
    
    // Dynamic/composite selections
    ByPartialId {
        partial_ids: Vec<PartialId>,
    },
    Custom {
        predicate: String,  // Serializable user-defined condition
    },
    Union(Vec<SpectralRegion>),
    Intersection(Vec<SpectralRegion>),
    Difference(Box<SpectralRegion>, Box<SpectralRegion>),
}
```

**Rationale**:
- Regions are persistent, named objects (not ephemeral UI selections)
- Support multiple selection criteria (frequency range, time range, tracking partial, etc.)
- Enable boolean operations (union, intersection) for complex selections
- Region colors aid visualization and musical organization
- Regions are reusable across transformations (apply same edit to multiple regions)
- Forms the basis of the selection system below

---

### 5. PitchRepresentation

**Purpose**: Provide multiple lenses for viewing/editing frequency data while maintaining consistency.

```rust
pub struct PitchRepresentation {
    frequency_hz: f32,
    reference_frequency_hz: f32,  // A4 = 440 (configurable for tuning systems)
}

impl PitchRepresentation {
    // Conversions (all derived from frequency_hz)
    pub fn to_midi_key(&self) -> f32 {
        69.0 + 12.0 * (self.frequency_hz / self.reference_frequency_hz).log2()
    }
    
    pub fn to_note_name(&self) -> NoteName {
        // C, C#, D, Eb, E, F, F#, G, G#, A, Bb, B
    }
    
    pub fn to_octave(&self) -> i32 {
        (self.to_midi_key() as i32 / 12) - 1
    }
    
    pub fn to_cents_from_equal_temperament(&self) -> f32 {
        let midi = self.to_midi_key();
        100.0 * (midi - midi.round())
    }
    
    pub fn to_ratio_from_fundamental(&self, fundamental: f32) -> f32 {
        self.frequency_hz / fundamental
    }
    
    pub fn to_just_interval(&self, fundamental: f32) -> Option<JustInterval> {
        // Try to match to simple ratios (3/2, 5/4, etc.)
    }
    
    // Inverse: set frequency from any representation
    pub fn from_midi_key(midi: f32, ref_freq: f32) -> Self { ... }
    pub fn from_note_name(note: &NoteName, octave: i32, cents: f32, ref_freq: f32) -> Self { ... }
    pub fn from_ratio_to_fundamental(ratio: f32, fundamental: f32) -> Self { ... }
}

pub enum NoteName {
    C, CSharp, D, EFlat, E, F, FSharp, G, GSharp, A, BFlat, B,
}

pub enum JustInterval {
    Unison,           // 1/1
    MinorSecond,      // 16/15
    MajorSecond,      // 9/8
    MinorThird,       // 6/5
    MajorThird,       // 5/4
    // ... etc
}
```

**Rationale**:
- Separates frequency storage from representation
- Single source of truth (frequency_hz)
- Enables seamless switching between views (Hz, MIDI, note names, ratios)
- Supports just intonation and microtonal work
- Reference frequency is configurable (supports non-standard tunings)
- Conversions always bidirectional and lossless

---

### 6. Transformation

**Purpose**: A reversible operation applied to spectral data for composition.

```rust
pub struct Transformation {
    pub transform_id: TransformId,
    pub name: String,
    pub operation: TransformOperation,
    pub target_regions: Vec<RegionId>,
    pub enabled: bool,
    pub chain_position: usize,  // Order in transformation chain
}

pub enum TransformOperation {
    // Frequency operations
    TransposePitch {
        semitones: f32,                      // 1.0 = one semitone up
        preserve_harmonic_relationships: bool,
    },
    ScaleFrequency {
        ratio: f32,                          // 2.0 = double
        pivot_hz: Option<f32>,               // Relative to this frequency
    },
    SetFrequency {
        target_hz: f32,
        interpolation: TimeInterpolation,
    },
    StretchFrequencyRange {
        from_range: (f32, f32),              // Hz
        to_range: (f32, f32),
    },
    
    // Amplitude operations
    ScaleAmplitude {
        multiplier: f32,
    },
    CompressAmplitude {
        threshold: f32,
        ratio: f32,                          // Compression ratio
        attack_ms: f32,
        release_ms: f32,
    },
    NormalizeAmplitude,
    
    // Temporal operations
    TimeStretch {
        factor: f32,                         // 2.0 = twice as long
        method: TimeStretchMethod,
    },
    FadeIn {
        duration_ms: f32,
    },
    FadeOut {
        duration_ms: f32,
    },
    
    // Phase operations
    RandomizePhase {
        seed: u64,
    },
    
    // Composite operations
    Sequence(Vec<TransformOperation>),
    Conditional {
        condition: String,
        if_true: Box<TransformOperation>,
        if_false: Option<Box<TransformOperation>>,
    },
    
    // Custom (scripted or user-defined)
    Custom {
        script: String,                      // Lua, Python, or DSL
    },
}

pub enum TimeInterpolation {
    Constant,
    Linear,
    Exponential,
    Spline,
}

pub enum TimeStretchMethod {
    PhaseVocoderSTPTQ,
    PhaseVocoderInstantaneousFrequency,
    GranularTimeStretching,
}
```

**Rationale**:
- Transformations are composable (sequence multiple operations)
- Each operation is reversible/undoable (never modifies source)
- Operations can be enabled/disabled without deleting
- Pivot point and preservation flags enable musical transposition workflows
- Supports both deterministic and stochastic operations (randomized phase)
- Extensible to custom scripting (future DSL for complex workflows)
- Separate from Selection to decouple "what to transform" from "how to transform"

---

### 7. Selection

**Purpose**: Track what the user has selected for editing/audition.

```rust
pub struct Selection {
    pub selection_id: SelectionId,
    pub analysis_id: AnalysisId,
    pub elements: SelectionElements,
    pub is_audible: bool,
}

pub enum SelectionElements {
    // Single elements
    SingleFrame(usize),
    SinglePartial(PartialId),
    
    // Ranges
    FrameRange {
        start: usize,
        end: usize,
    },
    FrequencyRange {
        min_hz: f32,
        max_hz: f32,
    },
    
    // Complex
    MultiplePartials(Vec<PartialId>),
    ByRegion(RegionId),
    ByCondition(String),
    
    // Temporal
    TimeRange {
        start_seconds: f32,
        end_seconds: f32,
    },
}
```

**Rationale**:
- Selection is tracked persistently (not ephemeral UI state)
- Can be saved and recalled
- Supports audible selection (listen to selected partials alone)
- Distinct from regions (temporary vs. named regions)

---

### 8. Session

**Purpose**: The workspace—collects all analyses, transformations, regions, and project state.

```rust
pub struct Session {
    pub session_id: SessionId,
    pub name: String,
    pub created_at: DateTime,
    pub modified_at: DateTime,
    
    // Core data
    pub audio_sources: HashMap<SourceId, AudioSource>,
    pub analyses: HashMap<AnalysisId, Analysis>,
    
    // Musical content
    pub transformations: HashMap<TransformId, Transformation>,
    pub regions: HashMap<RegionId, SpectralRegion>,
    pub selections: HashMap<SelectionId, Selection>,
    
    // State
    pub playback_state: PlaybackState,
    pub current_analysis_id: Option<AnalysisId>,
    pub current_selection_id: Option<SelectionId>,
    
    // History
    pub undo_stack: Vec<UndoableCommand>,
    pub redo_stack: Vec<UndoableCommand>,
    
    // Settings
    pub display_settings: DisplaySettings,
    pub tuning_reference: f32,  // A4 frequency
}

pub struct DisplaySettings {
    pub pitch_representation: PitchRepresentationKind,
    pub frequency_scale: FrequencyScale,
    pub colormap: Colormap,
    pub zoom_level: f32,
    pub playback_cursor_visible: bool,
}

pub enum PitchRepresentationKind {
    Hertz,
    MIDI,
    NoteName,
    Ratio,
    Cents,
}

pub enum FrequencyScale {
    Linear,
    Logarithmic,
}
```

**Rationale**:
- Central container for entire project
- Separates sources from analyses (many analyses per source)
- Separates transformations from regions (transformations reference regions)
- Maintains both undo/redo stacks (complete history)
- Display settings are persistent (remembered across sessions)
- Current selection and analysis are always tracked

---

### 9. PlaybackState

**Purpose**: Manage what is currently playing and how.

```rust
pub struct PlaybackState {
    pub is_playing: bool,
    pub playback_mode: PlaybackMode,
    pub cursor_time_seconds: f32,
    pub playback_speed: f32,          // 1.0 = normal
    pub loop_region: Option<LoopRegion>,
    pub audible_selection: Option<SelectionId>,  // Listen to selection only
}

pub enum PlaybackMode {
    Original,                          // Play original audio
    Analysis,                          // Play synthesized from analysis
    Transformed,                       // Play synthesized from transformed data
    Comparison,                        // A/B: original vs. transformed
}

pub struct LoopRegion {
    pub start_seconds: f32,
    pub end_seconds: f32,
    pub loop_count: Option<usize>,  // None = infinite
}
```

**Rationale**:
- Separates playback concerns from analysis
- Supports multiple playback modes (compare original vs. transformed)
- Loop region enables iterative editing
- Playback cursor is UI-independent (can be sync'd with visualization)

---

### 10. UndoableCommand

**Purpose**: Make every user action reversible while maintaining session integrity.

```rust
pub struct UndoableCommand {
    pub command_id: CommandId,
    pub description: String,
    pub timestamp: DateTime,
    pub operation: CommandOperation,
}

pub enum CommandOperation {
    // Data mutations
    ModifyTransformation {
        transform_id: TransformId,
        old_value: Transformation,
        new_value: Transformation,
    },
    CreateRegion {
        region: SpectralRegion,
    },
    DeleteRegion {
        region_id: RegionId,
        saved_region: SpectralRegion,
    },
    CreateSelection {
        selection: Selection,
    },
    ModifySelection {
        selection_id: SelectionId,
        old_value: Selection,
        new_value: Selection,
    },
    
    // Composite operations
    Batch(Vec<CommandOperation>),
}

impl UndoableCommand {
    pub fn undo(&mut self, session: &mut Session) { ... }
    pub fn redo(&mut self, session: &mut Session) { ... }
}
```

**Rationale**:
- Every user action is captured as a command
- Undo/redo is compositional (batch commands together)
- Full history is maintained (not destructive)
- Timestamps enable session replay/debugging
- Reversible operations allow safe experimentation

---

## Domain Model Relationships

```
Session
  ├─ AudioSource (input)
  │   └─ Analysis (output of analyzing this source)
  │       └─ SpectralFrame (at each time point)
  │           └─ Partial (each harmonic)
  │
  ├─ Transformation (musical operations)
  │   └─ targets → SpectralRegion (what to modify)
  │
  ├─ SpectralRegion (named selections)
  │   └─ selector → SpectralFrame / Partial
  │
  ├─ Selection (temporary user selection)
  │   └─ elements → SpectralFrame / Partial
  │
  ├─ PlaybackState (what's playing)
  │   └─ cursor_time → SpectralFrame
  │   └─ audible_selection → Selection
  │
  └─ UndoableCommand (history)
      └─ operation → modifies (Transformation|Region|Selection)
```

---

## Why This Design

### 1. **Separation of Analysis from Transformation**
   - Analysis is immutable (source of truth)
   - Transformations reference analysis but never modify it
   - Enables A/B comparison (original vs. transformed)
   - Allows re-analysis without losing user edits

### 2. **Explicit Regions & Selections**
   - Both persistent named objects
   - Support complex selection logic (boolean operations)
   - Regions are reusable (apply same transformation multiple times)
   - Selections are saved/recalled

### 3. **Full Undo/Redo History**
   - Every action is reversible
   - Supports creative experimentation (safe to try things)
   - Session replay for debugging
   - Timestamps for version control

### 4. **Multiple Pitch Representations**
   - Single frequency storage
   - Multiple views (Hz, MIDI, notes, ratios, cents)
   - Lossless conversions
   - Supports non-standard tunings and just intonation

### 5. **Composable Transformations**
   - Operations can be sequenced
   - Operations can be conditional (if frequency > X, then...)
   - Operations can be custom-scripted (future)
   - Each operation is independently reversible

### 6. **Extensible to Future Capabilities**
   - Tracks across frames (enable gestural composition)
   - Phase information (enable spectral morphing)
   - Vibratos and envelope information (enable expressive synthesis)
   - Custom scripting (enable complex compositional workflows)

---

## Analysis Pipeline

The analysis pipeline **populates** the domain model but doesn't define it.

```
AudioSource
    ↓
[Replaceable analysis backend: rustfft and simple peak detection in Phase 2]
    ↓
SpectralFrame[] (raw analysis)
    ↓
[Hungarian Partial Tracking]
    ↓
Observations + track IDs + trajectories
    ↓
Analysis {
  frames: SpectralFrame[],
  metadata: AnalysisMetadata,
  ...
}
    ↓
Session { analyses: {...} }
```

The analysis engine is **replaceable**:
- Start with simple peak-picking and Hungarian tracking
- Consider aubio or other analysis backends if user testing warrants it
- Future: machine learning-based detection
- User can always import pre-made analyses (Sigmund files)

---

## UI Implementation (Later)

Once domain model is finalized, UI can:

1. **Display Analyses**
   - Canvas/WebGL rendering of SpectralFrame data
   - Multiple frequency representations (Hz/MIDI/notes/ratio)
   - Timeline visualization with cursor

2. **Create/Edit Regions**
   - Click-drag to create frequency ranges
   - Shift-click to add to regions
   - Named, colored regions for organization

3. **Apply Transformations**
   - Transformation palette (preset operations)
   - Custom transformation builder
   - Preview before applying

4. **Manage Selections**
   - Visual highlighting of selected partials
   - Solo/mute selected partials
   - Audible playback of selection only

5. **Playback Control**
   - Original vs. transformed modes
   - Loop regions
   - Playback speed
   - A/B comparison

6. **History**
   - Undo/redo buttons
   - Command timeline view
   - Revert to saved checkpoint

---

## Future Compositional Capabilities

This domain model enables:

- **Partial Tracking & Morphing** - Transform one sound into another
- **Microtonal Composition** - Full just intonation support
- **Gestural Synthesis** - Define envelopes and vibratos on partials
- **Algorithmic Transformation** - Script complex operations
- **Multi-Source Composition** - Analyze multiple sounds, combine them
- **Real-time Performance** - Live input, real-time analysis and transformation
- **Spectral Morphing** - Smooth transitions between spectral frames
- **Harmonic Relationships** - Analyze and transform harmonic series

None of these are preempted by the current design; all are supported by the domain model.

---

## Implementation Priority

1. **Phase 1 (Complete)**: Domain model defined ✓
2. **Phase 2**: Analysis pipeline (populate Analysis from audio)
3. **Phase 3**: Transformation engine (apply TransformOperation)
4. **Phase 4**: Basic UI (visualize, select, transform)
5. **Phase 5**: Playback (synthesize and play transformed data)
6. **Phase 6**: Polish (undo/redo, sessions, export)

---

## Rust Type System

All structures are:
- Serializable (`serde`)
- Debuggable (`Debug`)
- Cloneable where appropriate
- Use unique IDs (UUID) for all persistent objects
- Immutable by default (use `&mut` only where needed)

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partial {
    #[serde(rename = "id")]
    pub partial_id: PartialId,  // UUID
    
    #[serde(rename = "analysis_id")]
    pub analysis_id: AnalysisId,  // UUID
    
    pub frequency_hz: f32,
    // ... rest of fields
}
```

This enables:
- Full session serialization (save/load projects)
- Undo/redo with cloned values
- Networking (send sessions over wire)
- Debugging (clear struct dumps)

---

## Example: Creating a Transformation

```rust
// User wants to transpose F partials up a minor third

// 1. Create a region
let region = SpectralRegion {
    region_id: RegionId::new(),
    name: "F partials".to_string(),
    selection: RegionSelector::ByFrequencyRange {
        min_hz: 340.0,  // F3
        max_hz: 360.0,
    },
    color: RGBA::blue(),
    locked: false,
};
session.regions.insert(region.region_id, region.clone());

// 2. Create a transformation
let transform = Transformation {
    transform_id: TransformId::new(),
    name: "F + minor third".to_string(),
    operation: TransformOperation::TransposePitch {
        semitones: 3.0,  // Minor third
        preserve_harmonic_relationships: true,
    },
    target_regions: vec![region.region_id],
    enabled: true,
    chain_position: 0,
};
session.transformations.insert(transform.transform_id, transform.clone());

// 3. Create undo command
let command = UndoableCommand {
    command_id: CommandId::new(),
    description: "Transpose F partials up minor third".to_string(),
    timestamp: DateTime::now(),
    operation: CommandOperation::CreateTransformation {
        transform: transform.clone(),
    },
};
session.undo_stack.push(command);

// 4. Render updated analysis
// (UI queries transformations, computes transformed partials, displays)

// 5. User hits undo
session.undo();
// (All changes reversed)
```

This example shows:
- Regions encapsulate the selection logic
- Transformations reference regions (not tight coupling)
- Full undo history
- Clear separation of concerns

---

Generated: January 2026
SPIVAC Domain Model - Designed for Modern Spectral Composition
