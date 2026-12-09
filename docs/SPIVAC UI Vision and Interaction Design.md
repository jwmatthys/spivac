# Spectral UI Vision and Interaction Design
**Status:** Proposed Design Specification  
**Audience:** Future SPIVAC UI Development  
**Purpose:** Define the user-facing interaction model for SPIVAC, independent of implementation details.

---

# 1. Design Philosophy

## Primary Goal

SPIVAC should present itself as a **spectral composition environment**, not as a graph editor, node editor, DSP patcher, or database browser.

The underlying architecture may contain:

- analyses
- tracks
- correspondence sets
- region matches
- spectral morphs
- transformations
- evaluation caches

but these concepts should remain largely invisible during ordinary use.

Users should spend most of their time looking at spectra and interacting directly with spectral material.

## Core Principle

### One Active Spectrum

At any moment there should be exactly one active spectrum or active analysis object.

The active spectrum is:

- visually dominant
- fully opaque
- directly editable
- the target of operations

All other spectra are contextual references.

### Reference Spectra

Additional analyses should appear as overlays.

Reference spectra:

- use reduced opacity
- cannot be accidentally edited
- provide visual comparison only

This creates a workflow similar to:

- layer comparison in Photoshop
- onion-skinning in animation software
- score overlays in notation software

rather than side-by-side comparison windows.

---

# 2. Workspace Layout

```text
+------------------------------------------------------+
| Material Browser                                     |
+---------+--------------------------------------------+
|         |                                            |
|         |                                            |
|         |                                            |
|         |                                            |
|         |                                            |
|         |         SPECTRAL CANVAS                    |
|         |                                            |
|         |                                            |
|         |                                            |
|         |                                            |
+---------+--------------------------------------------+
| Timeline / Audio Scrubber                            |
+------------------------------------------------------+
| Context-Sensitive Operations                         |
+------------------------------------------------------+
```

The spectral canvas should occupy the vast majority of screen space.

---

# 3. Material Browser

The Material Browser presents compositional materials rather than implementation details.

```text
MATERIALS
Bell Analysis
Bell Attack
Trombone Sustain
Bell→Trombone Morph
Quantized Morph
```

All analyses, extracted regions, frames, morphs, and derived materials appear
as peers in one list. Do not organize them by implementation type or display
provenance there. Restrained type glyphs may distinguish entries; type,
creation method, and provenance belong in the Inspector.

---

# 4. Spectral Canvas

## Coordinate System

- X axis = Time
- Y axis = Frequency

## Active Material

- Full opacity
- Strong colors
- Highest drawing priority

## Reference Material

- 15–40% opacity
- Context only

---

# 5. Selection Model

Selections are the primary interaction mechanism.

- Region selection
- Time selection
- Track selection
- Additive/subtractive/intersecting selections

---

# 6. Operation Workflow

Users operate on selected spectral materials.

```text
Select region
    ↓
Extract Region
```

```text
Select track
    ↓
Frequency Transform
```

The graph exists behind the scenes.

---

# 7. Transformation Interface

Operations are presented as dialogs or popup panels.

Examples:

- Frequency Transform
  - Additive
  - Multiplicative
  - Exponential
  - Invert
  - Future: Polynomial Mapping

- Quantize To Scale
  - Chromatic 12-TET
  - Chromatic 24-TET
  - Major
  - Natural Minor
  - Pentatonic Major
  - Pentatonic Minor

- Harmonic Stretch
  - Fundamental
  - Stretch Ratio

---

# 8. Spectral Morphing Visualization

```text
Source spectrum      25% opacity
Current morph       100% opacity
Target spectrum      25% opacity
```

The hybrid material remains visually dominant.

---

# 9. Frozen Material

```text
solid line     = active/live

dashed line    = frozen

dimmed line    = reference
```

---

# 10. Timeline and Scrubbing

The timeline should always remain visible.

Used for:

- playback
- scrubbing
- frame inspection
- selection synchronization

---

# 11. Keyboard Shortcuts

| Shortcut | Action |
|-----------|---------|
| ← / → | Previous / Next frame |
| ↑ / ↓ | More / Fewer harmonics displayed |
| H | Toggle Hz labels |
| N | Toggle note labels |
| T | Toggle track overlays |
| C | Toggle correspondence overlays |
| M | Cycle morph-overlay modes |
| Space | Play / Pause |

---

# 12. Progressive Disclosure

Basic users should primarily see:

- Audio
- Analysis
- Selections
- Operations

Advanced users may optionally inspect:

- Track Correspondence
- Region Matches
- Graph Structure

---

# 13. Future UI Features

## Polynomial Frequency Mapping

Future extension of Frequency Transform.

Potential controls:

- Pivot Frequency
- Coefficient List
- Warp Preview

## Spectral Morphing

```text
Select Analysis A
Select Analysis B
Create Correspondence
Create Region Match
Morph Slider
```

Allows exploration between:

```text
0% Source
50% Hybrid
100% Target
```

---

# 14. Long-Term Vision

SPIVAC should feel less like a technical audio-analysis tool and more like:

> An Illustrator or Photoshop for spectral structures.

Users manipulate:

- materials
- trajectories
- regions
- correspondences
- transformations

while the graph, persistence layer, and evaluation engine remain largely hidden.

The primary visual focus should always be the spectrum itself.
