# SPIVAC User Workflow Specification

**Status:** Draft v1.0
**Purpose:** Define the intended user workflows for composers using SPIVAC.

---

# 1. Design Goal

SPIVAC is designed to help composers discover, manipulate, compare, and transform pitch material derived from spectral analyses.

The primary workflow is:

```text
Analyze
→ Explore
→ Mark
→ Freeze
→ Extract
→ Transform
→ Compose
→ Export
```

---

# 2. Analyze Audio

## Import Audio

Users import one or more audio files.

Examples:

```text
Bell.wav
Trombone.wav
Voice.wav
Piano.wav
```

SPIVAC generates analyses and displays them in the Material Browser.

```text
Bell.wav
 └ Analysis

Trombone.wav
 └ Analysis
```

---

# 3. Explore Spectral Material

The user selects a material from the Material Browser.

Examples:

```text
Bell Analysis
Bell Attack Region
Bell→Trombone Morph
```

The selected material becomes the active display on the spectral canvas.

The user may:

- scrub through time
- step frame-by-frame
- inspect pitch trajectories
- compare reference overlays

---

# 4. Mark Interesting Moments

When the user discovers an interesting spectral state:

```text
M
```

creates a timeline marker.

Purpose:

```text
Remember this location.
```

Markers appear on the timeline but do not create materials.

Example:

```text
|-----A--------B--------C-----|
```

---

# 5. Audition Spectral States

## Play Material

```text
Space
```

Plays the selected material beginning at the current playhead position.

## Play From Beginning

```text
Shift + Space
```

Plays the selected material from its beginning.

## Freeze Audition

```text
F
```

Holds the current spectral frame and sustains it.

Purpose:

```text
Hear the harmonic content of a single frame.
```

Freeze is an audition tool only.

No new material is created.

---

# 6. Extract Compositional Material

When a frame is worth preserving and no region is selected:

```text
X
```

creates a new Extracted Frame.

Example:

```text
Extracted Frame 01
```

appears in the Material Browser.

Extracted Frames can:

- be transformed
- be quantized
- be morphed
- be exported
- be saved with the project

**Current Phase 3 limitation:** the backend does not yet materialize an
Extracted Frame. Until that capability is implemented, pressing `X` without an
active region reports that frame extraction is unavailable; the UI does not
create a demonstration or substitute material. Freeze remains an audition
operation and does not create an Extracted Frame.

---

# 7. Extract Regions

## Select a Region

The user selects a rectangular time/frequency region directly on the Spectral
Canvas:

```text
Mouse Down → Drag → Mouse Up → Region Selected
```

The selection becomes active immediately on mouse release. There is no
confirmation step and Enter is not required. Press `Esc` to clear the active
selection. A user may have zero or one active region selection.

The selection is aligned to the canvas time/frequency coordinates and its time
bounds are shown in alignment with the timeline. The Inspector displays the
selection's start/end time and minimum/maximum frequency. Track and observation
intersection counts may be shown when available; otherwise show a TODO
placeholder.

Future-capable editing should allow moving the whole selection, resizing each
edge, and resizing from any corner. Initial delivery may implement selection
creation and clearing without editing handles.

## Extract a Region

Example:

```text
Bell Attack
```

When a region exists, pressing `X` follows the Extract Region path and creates
a reusable material. No additional confirmation is required.

When no region exists, `X` follows the Extract Frame path and uses the current
playhead position to create a persistent Extracted Frame.

Example:

```text
Bell.wav
 ├ Analysis
 └ Bell Attack
```

---

# 8. Build Derived Materials

SPIVAC encourages iterative transformation.

Example:

```text
Bell Analysis
→ Extract Region
→ Frequency Transform
→ Quantize
→ Extract Frame
```

Each result becomes a new material.

Materials preserve provenance but behave as independent compositional objects.

---

# 9. Spectral Morph Workflow

## Create Morph Inputs

Select two analyses or regions.

Example:

```text
Bell Attack
Trombone Sustain
```

## Create Correspondence

SPIVAC computes track correspondence.

## Create Region Match

SPIVAC establishes region relationships.

## Create Spectral Morph

The resulting morph becomes a new material.

Example:

```text
Bell→Trombone Morph
```

The morph can be explored, auditioned, marked, frozen, extracted, transformed, and exported.

---

# 10. Compare Materials

The user may display reference materials as overlays.

Typical use:

```text
Reference = Bell
Active = Morph
Reference = Trombone
```

The active material remains visually dominant.

Reference materials provide context.

---

# 11. Pitch Discovery Workflow

A common compositional workflow:

```text
Analyze source
→ Morph materials
→ Mark interesting frames
→ Freeze audition
→ Extract promising frames
→ Export pitch data
```

The result is a collection of pitch structures discovered from spectral interactions.

---

# 12. Export Workflows

## Export Audio

Examples:

```text
Frequency-shifted audio
Quantized audio
Morphed audio
```

Formats:

```text
WAV
FLAC
AIFF
```

---

## Export Pitch Data (Primary Workflow)

The primary compositional export path.

Format:

```text
CSV
```

Example:

```csv
marker,time_s,pitch_name,cents,frequency_hz
A,1.602,C4,+14,263.75
A,1.602,G4,-3,391.32
```

This data may be imported into:

- spreadsheets
- composition notebooks
- analysis software
- custom workflows

---

## Export Text Summary

Example:

```text
MARKER A

C4
E4
G4
```

---

## Future Export

Planned:

```text
MusicXML
```

Intended workflow:

```text
SPIVAC
→ MusicXML
→ Dorico / MuseScore / Finale / Sibelius
```

---

# 13. Conceptual Model

## Mark

```text
Remember this.
```

Navigation.

## Freeze

```text
Hear this.
```

Audition.

## Extract

```text
Keep this.
```

Material creation. Region selection determines what Extract keeps: the active
region when one exists, otherwise the frame at the playhead.

---

# 14. Long-Term Vision

The user builds a collection of spectral materials.

Example:

```text
Bell.wav
 └ Analysis

Bell Attack

Bell→Trombone Morph

Extracted Frame 01

Quantized Morph
```

These materials can be explored, transformed, combined, and exported as the basis for new musical works.
