# SPIVAC User Interface Specification

**Status:** Draft v1.1

## 1. Design Philosophy

SPIVAC is a spectral composition environment.

The primary purpose of the application is:

> Discovering, transforming, organizing, and composing with pitch materials derived from spectral analyses.

The spectrum is always the primary object. Users should spend most of their time looking at spectra and interacting directly with spectral materials.

---

## 2. Core Workspace Layout

```text
+------------------------------------------------------+
| Project Toolbar                                      |
+---------+--------------------------------------+-----+
|         |                                      |     |
|Material |          Spectral Canvas             |Info |
| Browser |                                      |Pane |
|         |                                      |     |
+---------+--------------------------------------+-----+
| Timeline / Playhead / Markers                        |
+------------------------------------------------------+
| Context-Sensitive Operations                         |
+------------------------------------------------------+
```

### Inspector Pane

The information pane can be shown or hidden.

Shortcut:

```text
I
```

Toggle:

```text
Inspector Visible
↔
Inspector Hidden
```

When hidden, the spectral canvas expands to fill the available space.

---

## 3. Material Browser

The Material Browser presents one unified list of persistent compositional
materials. Every material is a first-class compositional object regardless of
how it was created.

The Material Browser answers:

> What materials do I have?

Material type is metadata, not browser hierarchy. Never group materials by
analysis, region, frame, morph, or transformation type.

Every material is shown as a peer in one unified list. Do not group entries by
analysis, region, frame, morph, or transformation type.

```text
MATERIALS
Bell.wav
Bell Attack
Trombone Sustain
Bell→Trombone Morph
Quantized Morph
Extracted Frame 01
```

Exactly one material is selected at a time.

The selected material determines:

- what is visually active
- what Space plays
- what transformations affect
- what exports are generated

Internal objects such as graph nodes, correspondence sets, and evaluator caches are not shown.

### Unified Material List

The browser is populated from every user-facing material in the open session.
Use restrained type glyphs for identification without category headings,
counts, folders, or provenance subtitles:

| Material type | Glyph |
| --- | --- |
| Analysis | `∿` |
| Region | `◇` |
| Frame | `◈` |
| Morph | `◆` |
| Derived | `▣` |

Type, creation method, and provenance belong in the Inspector. Browser rows
show the material name only. The empty state reads “No materials loaded. Open
an audio file to begin, or open a saved workspace.” The desktop app makes
**Open Audio** the primary first-run action; opening an audio file creates an
unsaved workspace. The supported import format is WAV. **Save Workspace**
saves the analyzed workspace as a `.spivac` session file when needed.

No material-level creation timestamp exists in the current session catalog.
The list therefore preserves serialized session order within each object
collection: persisted analyses first, followed by graph-derived materials in
node order. Freeze is transient and is not listed. Internal IDs remain hidden.

The catalog provides type, creation method, source name, string provenance,
duration, track count, and an optional observation count. Observation count
may be absent until the selected material is evaluated. Provenance is a
human-readable summary, not a fully structured lineage graph.

The Inspector answers:

> What is this material?

and

> Where did it come from?

Show material type, creation method, source material, provenance, available
track and observation counts, duration, and transformation history in the
Inspector. The current backend provides provenance summaries rather than a
fully structured or independently queryable transformation history.

### Audio-First Entry

The primary first-run workflow is:

```text
Open Audio
→ Analyze
→ Workspace Created
→ Explore Material
→ Transform
→ Save Workspace (optional)
```

Users do not need to understand session files before beginning to compose.
**Open Audio** is primary; **Open Workspace** remains the secondary action for
resuming saved work. Saving the workspace is optional until the user wants to
keep or share it.

Opening an existing saved workspace means selecting a `.spivac` session file. Opening
audio means selecting a WAV file for analysis in a new unsaved workspace.
Audio remains linked to its original file. Both actions require the SPIVAC
desktop app; the browser-only preview cannot access local files. When an
unsaved workspace is replaced or the desktop window closes, users can save,
discard, or cancel.

The session desktop bridge exposes the following commands:

- `open_session`: open and validate a `.spivac` session, then return its material catalog.
- `open_audio`: analyze a WAV file and create an unsaved, temporary workspace.
- `save_session_as`: persist the active workspace to a user-selected `.spivac` file.
- `reload_session`: reload the active session from disk and refresh its catalog.
- `get_material_view`: evaluate a selected material and return display-ready observations.
- `extract_region`: persist the selected region as a derived analysis, save the session, and return the refreshed catalog.
- `apply_region_operation`: extract the selected rectangle into an evaluator input, apply a supported transformation, persist the graph revision, and return the refreshed catalog.
- `render_material`: evaluate a material or transient freeze and render mono PCM for audition without creating a material.
- `freeze_material`: evaluate the frame nearest the playhead for a temporary frozen canvas overlay without persistence.

---

## 4. Timeline and Playhead

### Shared Time Axis

The timeline and spectral canvas must share the same horizontal coordinate system.

The playhead is represented as a single vertical line extending through:

- the spectral canvas
- the timeline

Markers are likewise vertically aligned in both locations.

### Markers

Markers are lightweight navigation aids.

Shortcut:

```text
M
```

Markers:

- do not create materials
- are not exportable
- remain attached to timeline positions

Example:

```text
|-----A--------B--------C-----|
```

### Marker Navigation

```text
Shift + ←
```

Previous marker.

```text
Shift + →
```

Next marker.

---

## 5. Spectral Canvas

Coordinate system:

```text
X axis = Time
Y axis = Frequency
```

The canvas is the primary interaction surface.

### Region Selection

Region selection is immediate and uses a rectangular time/frequency range:

```text
Mouse Down → Drag → Mouse Up → Region Selected
```

The selection becomes active on mouse release. There is no confirmation step;
do not require Enter.

The active selection is shown with a cyan outline and subtle translucent fill,
visually distinct from material trajectories. Its horizontal bounds use the
same time coordinate system as the canvas and timeline.

Drag inside the selection to move it. Drag any of the four edge handles to
resize that edge, or any of the four corner handles to resize two adjoining
edges. Handles use small, dark-filled cyan markers and appear only for an
active selection. Hovering a move area, edge, or corner changes the cursor to
communicate the available interaction.

Movement and resizing update the active selection continuously, preserving its
shape when moved and keeping it inside the plot bounds when edited. The same
selection state drives the canvas, timeline, Inspector, extraction, and region
transform operations; editing does not create a separate selection object.

Press `Esc` to clear the active region selection. At most one region selection
may be active.

When a selection exists, the Inspector updates while it is edited and displays
Start Time, End Time, Duration, Min Frequency, Max Frequency, and Frequency
Range. Show Tracks Intersecting and Observations Intersecting when those values
are available; otherwise display TODO placeholders.

### Visual Priority

Active Material:

```text
100% opacity
```

Reference Materials:

```text
15–40% opacity
```

Reference materials serve as context only.

---

## 6. Layer System

SPIVAC uses layers rather than separate modes.

The spectrum remains visible at all times.

### Composer Layers (Default)

```text
☑ Pitch Labels
☑ Reference Materials
☑ Frozen Materials
☑ Pitch Grid
```

### Analysis Layers

```text
☐ Observation Points
☐ Track IDs
☐ Correspondence
☐ Region Matches
```

### Diagnostic Layers

```text
☐ Statistics
☐ Validation
☐ Debug Information
```

---

## 7. Hover Labels

Hover information appears directly on the spectral canvas adjacent to the hovered trajectory.

Hover information does not appear in the inspector by default.

### Pitch Label Mode

Example:

```text
C4
+14 cents
```

or

```text
A4
-3 cents
```

If the deviation is effectively zero:

```text
C4
```

### Frequency Label Mode

Example:

```text
449.8 Hz
```

### Toggle

Shortcut:

```text
Tab
```

Switches:

```text
Pitch Labels
↔
Frequency Labels
```

Only one label system is active at a time.

---

## 8. Auditioning

All audition operations act on the currently selected material.

### Play From Playhead

Shortcut:

```text
Space
```

Play selected material from current playhead position.
Press Space again to stop, including while rendering.

### Play From Beginning

Shortcut:

```text
Shift + Space
```

Play selected material from its beginning.
This restarts audition even if another audition is playing.

### Freeze

Shortcut:

```text
F
```

Evaluate the frame nearest the playhead, display its observations as a
temporary overlay, and audition its sustained spectrum. For a static material,
audition that material directly. Freeze does not add a material.

All material types use the same evaluator and offline additive renderer.
Static frames sound for two seconds with a 20 ms attack and release. Temporal
materials use their evaluated frame timestamps; playback at the exact end
reports that no audio remains. The playhead indicates the start position and
does not follow playback in this phase. Audio output uses the desktop WebView's
Web Audio device; rendering, output failures, and interrupted output are
reported in the workspace.

Purpose:

> Hear the harmonic structure of the current frame as a sustained sonority.

Characteristics:

- no material created
- no persistence
- audition only

---

## 9. Frame Operations

### Mark Frame

Shortcut:

```text
M
```

Creates a marker.

### Extract Frame

Shortcut:

```text
X
```

When no region selection exists, creates a persistent material from the
current frame.

The nearest analysis frame is resolved at the playhead (earlier on a tie) and
saved as a graph-backed static material. It survives saving and reopening a
workspace. The material represents a zero-duration spectral state; its canvas
uses a display-only time window. The Inspector shows the resolved frame time.

Example:

```text
Extracted Frame 01
```

appears in the Material Browser.

When a region selection exists, `X` extracts that region instead. Extraction
uses the active selection immediately; there is no Enter-based confirmation.

### Selection and Extraction Shortcuts

```text
Esc
```

Clears the active region selection.

```text
X
```

Extracts the active region if one exists; otherwise extracts the frame at the
playhead. The region selection determines what Extract means.

### Context Menu

Right-click on the spectral canvas:

With an active region:

```text
Extract Region
──────────────────────
Frequency Transform
Quantize To Scale
Harmonic Stretch
──────────────────────
Properties
Clear Selection
```

Without a region:

```text
Mark Frame
Freeze
Extract Frame
──────────────────────
Properties
```

The context menu and Inspector expose the same region transformation actions.
The Inspector also offers these transforms for an entire static frame without
a region selection. Extract Frame requires a temporal source. `Properties`
shows the Inspector. `Freeze` displays and auditions a transient frame.

---

## 10. Spectral Morphing Display

Morphs are first-class materials.

Display:

```text
Source Overlay      25%
Morph              100%
Target Overlay      25%
```

The active morph remains dominant.

---

## 11. Transformations

Examples:

- Frequency Transform
- Quantize To Scale
- Harmonic Stretch
- Spectral Morph

Transformations operate on the currently selected material.

Graph structures remain hidden.

### Region Transform Dialogs

Selecting a region transformation from either the context menu or Inspector
opens a compact dialog. Apply evaluates and persists a new derived material
through the existing backend evaluator; it does not implement transformation
math in the frontend.

- **Frequency Transform:** Additive, Multiplicative, or Exponential mode and an amount. Exponential mode uses a fixed 440 Hz (A4) pivot.
- **Quantize To Scale:** Major, Natural Minor, Chromatic 12-TET, Pentatonic Major, or Pentatonic Minor; root note C through B. The root note is converted to its equal-tempered frequency at octave 4, and the backend uses a fixed 100-cent tolerance.
- **Harmonic Stretch:** positive fundamental frequency and positive stretch ratio.

Invalid numeric values are rejected in the dialog and backend failures are
shown to the user. Successful operations refresh the Material Browser and
select the resulting material.

---

## 12. Export

### Audio Export

Formats:

- WAV
- FLAC
- AIFF

Supports transformed and morphed materials.

### CSV Export (Primary)

Primary compositional export format.

Example:

```csv
marker,time_s,pitch_name,cents,frequency_hz
A,1.602,C4,+14,263.75
A,1.602,G4,-3,391.32
```

### Text Export

Example:

```text
MARKER A

C4
E4
G4
```

### Future Export

Planned:

```text
MusicXML
```

---

## 13. Conceptual Distinctions

### Mark

Purpose:

```text
Remember this.
```

Navigation only.

### Freeze

Purpose:

```text
Hear this.
```

Audition only.

### Extract

Purpose:

```text
Keep this.
```

Creates persistent compositional material. With an active region selection,
Extract keeps that region; without one, it keeps the frame at the playhead.

---

## 14. Long-Term Vision

SPIVAC should feel less like an analysis tool and more like:

> An Illustrator or Photoshop for spectral composition.

Users manipulate:

- analyses
- regions
- extracted frames
- transformations
- morphs

while implementation details remain hidden.

The spectrum remains the center of the interface.
