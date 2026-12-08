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

The Material Browser contains persistent compositional materials.

Examples:

```text
Bell.wav
 └ Analysis

Bell Attack
 └ Region

Bell→Trombone Morph

Extracted Frame 01

Quantized Morph
```

Exactly one material is selected at a time.

The selected material determines:

- what is visually active
- what Space plays
- what transformations affect
- what exports are generated

Internal objects such as graph nodes, correspondence sets, and evaluator caches are not shown.

### Session Material Mapping

The browser is populated from the open session. User-facing groups map to
persisted or evaluable session objects as follows:

| Browser group | Session object |
| --- | --- |
| Analyses | Persisted analysis records, excluding recognized derived-analysis backends |
| Regions | Persisted `spivac.region_extraction` analyses and unmaterialized region-selection graph nodes |
| Extracted Frames | Persisted frame materials, when frame materialization is supported |
| Morph Materials | Persisted `spivac.spectral_morph` analyses |
| Derived Materials | Other evaluable temporal/static transformation nodes |

Freeze is an audition operation, not a material, and is not listed in the
Material Browser. Internal IDs are used only to connect UI selections to
session commands; they are not displayed as material names.

The Phase 3 desktop bridge exposes these commands:

- `open_session`: open and validate a `.spivac` session, then return its material catalog.
- `reload_session`: reload the active session from disk and refresh its catalog.
- `get_material_view`: evaluate a selected material and return display-ready observations.
- `extract_region`: persist the selected region as a derived analysis, save the session, and return the refreshed catalog.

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

Selection editing should support moving the complete rectangle, resizing each
of its four edges, and resizing from any corner. Edge and corner editing are
future-capable requirements; the initial implementation may provide creation
and clearing only.

Press `Esc` to clear the active region selection. At most one region selection
may be active.

When a selection exists, the Inspector displays Selection, Start Time, End
Time, Min Frequency, and Max Frequency. Show Tracks Intersecting and
Observations Intersecting when those values are available; otherwise display
TODO placeholders.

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

### Play From Beginning

Shortcut:

```text
Shift + Space
```

Play selected material from its beginning.

### Freeze Audition

Shortcut:

```text
F
```

Freeze and sustain the current spectral frame.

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

```text
Mark Frame            M
Freeze                F
Extract Region/Frame  X
──────────────────────
Extract Region
──────────────────────
Play From Here
```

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
