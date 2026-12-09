# SPIVAC User Workflow Specification

**Status:** Draft v1.0
**Purpose:** Define the intended user workflows for composers using SPIVAC.

---

# 1. Design Goal

SPIVAC is designed to help composers discover, manipulate, compare, and transform pitch material derived from spectral analyses.

The audio-first primary workflow is:

```text
Open Audio
→ Analyze
→ Workspace Created
→ Explore Material
→ Transform
→ Save Workspace (optional)
```

After exploring and transforming, users may also mark, freeze, extract,
compose, and export materials as those capabilities become available.

---

# 2. Analyze Audio

## Import Audio

With no workspace open, users start with **Open Audio** and select a WAV file.
SPIVAC analyzes the file and opens an unsaved workspace containing its analysis.
The source audio remains linked at its original location. Users can save the
workspace as a `.spivac` session at any time using **Save Workspace**.

Before replacing or closing an unsaved workspace, SPIVAC offers Save, Discard,
and Cancel. **Open Workspace** is the secondary action for loading a previously
saved `.spivac` session. The browser-only preview cannot open local files; file
import and session commands require the desktop app.

The initial audio importer supports WAV files only.
Each audio file starts its own workspace; adding several source files to one
workspace is not available yet.

Example input:

```text
Bell.wav
```

SPIVAC analyzes the file and displays its material in the Material Browser.

```text
MATERIALS
Bell.wav
```

The Material Browser answers:

> What materials do I have?

It presents analyses, extracted regions, frames, morphs, and other derived
materials together as first-class compositional peers. Material type is
metadata, not browser hierarchy; do not create category groups, folders, or
nested rows.

The Inspector answers:

> What is this material?

and

> Where did it come from?

It is the home for material type, creation method, source material, provenance,
available track and observation counts, duration, and transformation history.
Current backend provenance is a human-readable summary, not a fully
structured lineage record.

---

# 3. Explore Spectral Material

The user selects a material from the Material Browser.

Examples:

```text
Bell.wav
Bell Attack
Bell→Trombone Morph
Quantized Morph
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
Press Space again to stop; if rendering is still underway, its result will not
be played.

## Play From Beginning

```text
Shift + Space
```

Plays the selected material from its beginning, replacing any current audition.

## Freeze Audition

```text
F
```

Evaluates the frame nearest the playhead, displays a temporary overlay, and
auditions its spectrum for two seconds. A selected static material is auditioned
directly. Freeze is transient: it creates no material and is not persisted.

Purpose:

```text
Hear the harmonic content of a single frame.
```

Audition uses offline additive resynthesis, not the original recorded audio.
Temporal materials play over their evaluated frame times; static and single-frame
materials sound for two seconds. A 20 ms attack and release soften boundaries.
At the exact end of a temporal material no audio remains, so move the playhead
earlier or use Shift+Space. The playhead does not advance during playback.

---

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

Extracted frames can be selected, transformed, quantized, and saved with the
workspace. They are zero-duration spectral states backed by the existing Freeze
evaluator, with the nearest frame resolved earlier on a tie. The canvas uses a
display-only time window; the Inspector shows the resolved source time. Freeze
remains a separate transient overlay and does not create an Extracted Frame.
Material export and morphing static frames are future workflows.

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
bounds are shown in alignment with the timeline. Drag inside the active region
to move it; drag its left, right, top, or bottom edge to resize that edge; drag
a corner to resize two adjoining edges. Small cyan handles and resize/move
cursors communicate the available targets.

Edits update the same active selection continuously, remain within the canvas
plot, and preserve the selection's dimensions when moved. The Inspector updates
during the gesture with start/end time, duration, minimum/maximum frequency,
and frequency range. Extraction and region transforms use the edited bounds
without requiring the selection to be recreated. Track and observation
intersection counts may be shown when available; otherwise show a TODO
placeholder.

## Extract a Region

Example:

```text
Bell Attack
```

When a region exists, pressing `X` follows the Extract Region path and creates
a reusable material. No additional confirmation is required.

When no region exists, `X` extracts a persistent frame at the current playhead
position from the active temporal material.

Example:

```text
MATERIALS
Bell.wav
Bell Attack
```

## Transform a Region

Right-click the Spectral Canvas with a region selected to open:

```text
Extract Region
Frequency Transform
Quantize To Scale
Harmonic Stretch
Properties
Clear Selection
```

Frequency Transform, Quantize To Scale, and Harmonic Stretch open focused
dialogs. Their operations use the existing evaluator and create a persisted
derived material; the result appears in the Material Browser and becomes
active. The Inspector offers the same three actions while a region is selected.

Current dialog defaults and constraints:

- Exponential Frequency Transform uses a fixed 440 Hz pivot.
- Quantize To Scale converts the selected C-B root at octave 4 to frequency
  and uses a fixed 100-cent tolerance.
- Harmonic Stretch requires positive fundamental frequency and ratio.

Without a region, the context menu offers Mark Frame, Freeze, Extract Frame,
and Properties. For a selected static frame, the Inspector offers the same
three transforms for the whole frame without a region. Freeze shows a temporary
overlay and auditions it without creating a material.

---

# 8. Build Derived Materials

SPIVAC encourages iterative transformation.

Example:

```text
Bell.wav
→ Extract Region
→ Frequency Transform
→ Quantize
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
MATERIALS
Bell.wav
Bell Attack
Bell→Trombone Morph
Quantized Morph
```

These materials can be explored, transformed, combined, and exported as the basis for new musical works.
