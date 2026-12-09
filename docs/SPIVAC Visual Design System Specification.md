# SPIVAC Visual Design System Specification

**Status:** Draft v1.0
**Purpose:** Define the visual language, rendering priorities, interaction feedback, and aesthetic principles of the SPIVAC interface.

---

# 1. Design Philosophy

SPIVAC should feel like:

> A professional composition instrument for spectral materials.

SPIVAC should not resemble:

- a DAW
- a spreadsheet
- a node editor
- a debugging tool

The visual emphasis should always remain on the spectrum.

---

# 2. Visual Hierarchy

Priority order:

1. Active Material
2. Hovered Track
3. Selected Track
4. Active Region Selection
5. Frozen Audition
6. Reference Materials
7. Analysis Layers
8. Diagnostic Layers
9. Application Chrome

The spectral canvas is always the dominant visual element.

Time zoom preserves the shared horizontal alignment of the canvas and timeline.
Clip off-screen trajectories, overlays, selections, and playhead without
changing their material coordinates; keep the existing restrained visual
hierarchy rather than adding navigation chrome.

---

# 3. Color System

## Active Material

Rank colors:

```text
HSV cyan (strongest) through purple (weakest visible)
```

Purpose:

- active analysis
- active morph
- active region
- active extracted frame

Opacity:

```text
100%
```

---

## Reference Materials

Use desaturated color variants.

Examples:

```text
Bell Material      Amber
Trombone Material  Lavender
```

Opacity:

```text
15–40%
```

Purpose:

Visual comparison only.

## Material Browser Rows

Render every persistent compositional material as a peer in one compact list,
without folders, counts, or type-based sections. The Material Browser answers
“What materials do I have?” Material type is metadata, not browser hierarchy.
Use the existing muted palette and restrained glyphs (`∿` Analysis, `◇`
Region, `◈` Frame, `◆` Morph, `▣` Derived) for quick recognition. Keep
material names primary; omit provenance and creation details from browser
rows. The Inspector answers “What is this material?” and “Where did it come
from?” and displays its type, creation method, source, provenance, and
available transformation history.

The primary entry experience is audio-first: Open Audio, analyze, explore and
transform materials, then save the workspace optionally. Open Workspace is a
secondary action for returning to saved work; the chrome should not imply that
users need to understand session files before beginning.

---

## Hovered Track

```text
White Highlight
```

Slightly thicker line.

Temporary.

---

## Selected Track

```text
Bright White
```

Persistent until deselected.

---

## Frozen Audition

```text
White
```

Freeze renders a temporary observation overlay at the playhead, using
exposure-rank colors with white outlines and glow, and auditions it without
creating a persistent material. Rendering and playback state remain visually
subordinate in the status bar.

Indicates the inspected frozen spectral state.

---

# 4. Canvas Background

Dark theme is primary.

Example range:

```text
#121417
#181B1F
#20242A
```

Background should be neutral.

Spectral information provides the color.

---

# 5. Typography

## Canvas Labels

Examples:

```text
C4
+14 cents
```

or:

```text
449.8 Hz
```

Requirements:

- crisp
- highly legible
- compact
- low visual weight

---

## Information Panels

Use a clean modern sans-serif typography system.

Emphasis hierarchy:

- Headings
- Subheadings
- Metadata
- Diagnostics

---

# 6. Hover Labels

Hover labels appear directly on the canvas.

Never place primary pitch information only in the inspector.

## Pitch Mode

```text
C4
+14 cents
```

## Frequency Mode

```text
449.8 Hz
```

Hover labels:

- appear near the track
- move with the cursor
- avoid obscuring trajectories

---

## Region Selection

The active time/frequency region is rendered with a cyan outline and subtle
translucent fill. Keep the rectangle distinct from active and reference
trajectories without obscuring spectral material.

Selection geometry stays aligned with the canvas axes and corresponding time
bounds on the timeline. Selection appears immediately on pointer release;
do not use a flashing marquee or require confirmation.

An active selection has small dark-filled cyan handles at its corners and edge
centers. Hover feedback brightens the selection slightly and uses move,
horizontal-resize, vertical-resize, or diagonal-resize cursors as appropriate.
Keep handles visible but restrained so the spectrum stays visually dominant.
Dragging inside the rectangle moves it; dragging an edge or corner resizes it.
Clamp edits to the plot bounds and keep the rectangle valid.

---

# 7. Pitch Grid

Optional layer.

Displays note references:

```text
C6
B5
A5
G5
...
```

Rendered as subtle horizontal guide lines.

Purpose:

- composition
- quantization
- morph evaluation

The grid must never dominate the spectrum.

---

# 8. Marker Design

Markers are timeline-only objects.

Example:

```text
A
B
C
```

Markers appear:

- on the timeline
- aligned with the canvas

Markers do not create materials.

Markers should be visually lightweight.

---

# 9. Extracted Frame Design

Extracted Frames appear in the Material Browser.

Suggested icon:

```text
◇
```

or

```text
◈
```

Extracted Frames are persistent compositional materials.

---

# 10. Morph Visualization

Display all morphs using layered rendering.

Example:

```text
Source Overlay      25%
Morph              100%
Target Overlay      25%
```

The current morph state remains visually dominant.

---

# 11. Correspondence Layer

Disabled by default.

When enabled:

- show track relationships
- highlight related trajectories
- avoid full-canvas clutter

Recommended behavior:

Selecting a track highlights matching tracks.

Avoid displaying large numbers of crossing lines.

---

# 12. Analysis Layers

Analysis layers are overlays.

Examples:

```text
Observations
Track IDs
Correspondence
Region Matches
```

They should never replace the spectrum.

The spectrum remains visible at all times.

---

# 13. Inspector Panel

Toggle:

```text
I
```

Contains:

- material metadata
- transformation settings
- match summaries
- diagnostics
- export tools

The inspector should not be required for ordinary composition.

Harmonic Exposure uses a compact count and subdued increment/decrement
buttons in the Inspector. Keyboard arrows provide the same control without
requiring the panel. Trajectory segments outside each frame's strongest
partials disappear rather than being dimmed, with no line across hidden gaps.
Untracked temporal observations are excluded from the active display and
audition. Reference overlays retain their existing subdued styling.
The frequency axis starts at 20 Hz. Active observations use an HSV ramp
from cyan for the strongest to purple for the weakest visible partial in
each frame; colors interpolate along trajectories as their rankings change.

---

# 14. Operation Menus and Dialogs

The spectral canvas context menu is compact and subordinate to the spectrum.
Use restrained separators between extraction, transformation, and general
actions. Unavailable operations remain visibly disabled and explain why.

Transform dialogs identify whether they affect the material or selected region,
and use the dark panel palette, compact labeled controls, and clear Cancel/Apply
actions. Keep the canvas visible behind a subtle backdrop
where practical. Validation errors should be readable and must not silently
discard invalid values.

Region transformations are also available as Inspector buttons. Both entry
points should use the same operation actions and produce consistent feedback.

---

# 15. Animation and Feedback

Animations should be subtle.

Examples:

- marker creation
- extraction events
- material selection
- freeze activation

Target feel:

```text
Precise
Responsive
Professional
```

Not playful.

---

# 16. Accessibility

Requirements:

- colorblind-safe differentiation
- high contrast text
- keyboard-first workflow support
- scalable UI

The interface should remain usable without reliance on color alone.

---

# 17. Long-Term Visual Identity

SPIVAC should ultimately feel like:

> Illustrator for spectral composition.

The user should perceive:

- spectral materials
- trajectories
- transformations
- relationships

rather than implementation details.

The spectrum remains the visual center of the application.
