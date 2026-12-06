# UI Workflow Specification

## Purpose

SPIVAC is a spectral composition instrument. Its workspace should help a
composer discover material, transform it, compare alternatives, layer ideas,
and hear the results. Analysis supplies the material; configuring analysis is
not the main activity.

The central workflow is:

```text
Open audio -> locate a moment -> freeze -> select -> transform
           -> audition / compare -> develop variants -> render
```

This is a product and interaction specification, not an implementation.
It builds on [MUSICAL_OPERATIONS.md](MUSICAL_OPERATIONS.md),
[NON_DESTRUCTIVE_EDITING_MODEL.md](NON_DESTRUCTIVE_EDITING_MODEL.md),
[COMPUTATION_AND_CACHING_MODEL.md](COMPUTATION_AND_CACHING_MODEL.md), and
[RENDERING_AND_PLAYBACK_MODEL.md](RENDERING_AND_PLAYBACK_MODEL.md).

## Principles

1. **Source material is accessible.** Opening, navigating, playing and
   freezing audio are prominent actions.
2. **Transformations are central.** Freeze, filter, quantize and transpose
   are easy to discover. Advanced analysis settings do not dominate the
   workspace.
3. **Views support musical decisions.** Show pitch, partials, timing and
   differences in ways that help users choose what to do next.
4. **Audition is integral.** Preview supported operations without a file
   export. Keep the audible source and current preview state visible.
5. **Experimentation is safe.** Edits are non-destructive; versions, undo,
   redo and branches preserve the user's work.

## Workspace

The application has one workspace with five persistent areas:

```text
+------------------------------------------------------------------+
| Toolbar: Open Audio | Save | Undo | Redo | Compare | Render | ... |
+------------------------------------------------------------------+
|                                                                  |
|             Source / Spectral View  (primary area)               |
|                                                                  |
+-------------------------------+----------------------------------+
| Object Inspector              | Layer Stack                      |
| selection / operations        | sources / layers / variants      |
+-------------------------------+----------------------------------+
| Transport / Audition Bar                                        |
+------------------------------------------------------------------+
```

The source/spectral view receives the most space; the layer stack is the
second most prominent area. Panels are resizable. At smaller window sizes,
compact layouts must preserve access to all five areas without discarding
session state. Visual hierarchy should make transformation controls more
prominent than technical analysis settings.

### Toolbar

Always visible: **Open Audio**, **Save Session**, **Undo**, **Redo**,
**Compare**, **Render**, and **Preferences**. Indicate unsaved changes and
offer the normal system save/open flows. Preferences contains advanced
analysis settings; FFT and tracking controls are not toolbar controls.

Undo and redo show their next action where practical and are disabled with
an explanation when unavailable. Compare and Render remain visible, with
clear availability when there is no suitable material.

### Source / Spectral View

Default to a time-frequency spectrogram heatmap with a logarithmic frequency
axis, linear time, viridis amplitude coloring, playback cursor and region
selection. Offer zoom and time navigation, with a way to return to the whole
source. Show frequency in Hz or pitch notation, including note, octave and
cent deviation where applicable.

Display modes:

| Mode | Purpose |
| --- | --- |
| Spectrogram | Find promising time-frequency material. |
| Partial lines | Follow detected trajectories and identify useful partials. |
| Frozen view | Inspect and edit a static spectrum in frequency or pitch space. |
| Comparison view | Show baseline and transformed material, or two chosen versions. |

The heatmap must describe the data actually displayed. A true spectrogram
requires suitable time-frequency magnitude data produced during explicit
analysis and retained or generated from retained analysis intermediates.
Peak observations alone are not a full spectrogram. If only peaks are
available, explicitly label a partial-derived heatmap as such, offer partial
lines, and do not silently re-analyze audio or present it as a full
spectrogram. Retaining a suitable visualization summary during analysis is
the preferred path to the default view; its storage and resolution need
validation against the caching model.

Distinguish **display filtering** from a committed partial-filter
transformation. Hiding items in the view alone must not silently change the
audible or exported result.

### Object Inspector

The inspector is context-sensitive. It shows the selected layer,
transformation, region or partial set and only relevant controls. For a
frozen layer it exposes prominent **Filter**, **Quantize**, **Transpose**,
and gain controls. Stretch and Morph are visible as capabilities only when
available; unavailable future operations must not look executable.

Show an ordered transformation stack with parameters and enabled state.
Changes preview before commitment and do not overwrite source data. Provide
an understandable way to cancel a preview or commit a single undoable edit.
Direct partial frequency and amplitude edits are represented as transformations.

### Layer Stack

Display each layer's name, type, visibility and, where supported, mute and
solo state. Allow rename, duplicate and reorder; make clear which layer is
selected and which sound is currently being auditioned.

- Duplicate creates a new layer/variant referencing existing immutable
  material; it does not duplicate audio or analysis.
- Reordering changes stack order, not the order of transformations inside a
  layer. Visual visibility does not imply audio mute.
- Phase 2 can organize multiple frozen variants and audition one at a time.
  Until mixing exists, mute/solo and multiple-layer playback controls must be
  clearly unavailable rather than implying a mix is audible.
- Phase 3 or later adds simultaneous layer mixing, mute/solo routing and
  multi-layer rendering. A layer list must not be presented as a completed DAW
  mixer before that capability exists.

### Transport / Audition Bar

Always visible: **Play Source**, **Pause**, **Stop**, **Loop Region**,
**Freeze Current Position**, and **A/B**. Show the current audition target
and mode: original source, frozen synthesis, trajectory synthesis, or
original-plus-transformed mix. Only modes supported by the current phase are
enabled. Cursor and playback status should remain understandable when a
frozen layer is sustaining while the source cursor is stationary.

Proposed shortcuts:

| Shortcut | Action |
| --- | --- |
| Space | Play or pause the active audition target |
| F | Freeze the current source position |
| A | Store the current committed version in comparison slot A |
| B | Store the current committed version in comparison slot B |
| R | Open Render |

Shortcuts apply only when the workspace has focus and do not intercept text
entry, dialogs, or platform accessibility/system shortcuts. Actions also
have visible, keyboard-accessible controls; shortcuts are discoverable and
should be configurable if they conflict with local conventions.

## Source readiness and analysis

1. **Open Audio** selects a source. The primary confirmation is labeled
   **Open & Analyze** and explicitly starts the configured offline analysis;
   offer **Open without analysis** as an alternative. Neither requires the
   composer to configure FFT parameters.
2. Show analysis progress, cancellation and errors. The source can be played
   when decoding is ready; freezing requires a completed, available analysis
   frame. Show why Freeze is unavailable while analysis is pending or failed.
3. Once analysis is ready, cursor movement and freeze use stored results.
   The frozen layer records the requested position and resolved frame.
4. If the source audio is missing or changed, report it and offer relinking.
   A saved analysis can still support frozen synthesis; original playback
   requires the source.

Editing, previewing, switching branches and cache misses never silently
restart analysis. Advanced settings can initiate an explicit new analysis,
which creates a new analysis identity; existing layers and selections remain
bound to their original analysis.

## Workflows

### 1. Discover material

**Goal:** Find an interesting moment and make it editable.

1. Open a recording and allow analysis to complete.
2. Play the source while watching the time-frequency view and cursor.
3. Seek or zoom; optionally select and loop a region.
4. Position the cursor and choose **Freeze**.
5. Create and select a new frozen layer; show the resolved source time and
   its baseline spectrum.

**Result:** A persistent, non-destructive frozen layer linked to its source.
The discovery goal is 5–15 seconds from an already loaded, analyzed, playable
source to a successful freeze. This is a usability target, not a measured
performance guarantee; analysis and file-open time are measured separately
and still count toward the five-minute first-use goal.

### 2. Freeze and explore

1. In the frozen view, select individual partials or a range.
2. Adjust partial or layer gain, or choose a frequency filter.
3. Hear the preview without exporting a file.
4. Commit to create transformation nodes, or cancel to restore the prior
   committed version.

Show when a new preview is being prepared and which version is audible.
Rapid changes should update sound as quickly as feasible. If computation is
pending, do not claim the new parameters are already audible; a previous
preview must be visibly identified or stopped. Only the latest valid request
may replace the sound.

### 3. Quantize

1. Select a frozen layer and, optionally, a partial selection.
2. Choose **Quantize** and a scale: chromatic, major, minor, whole tone,
   octatonic or user-defined.
3. Specify the root and tuning reference needed to make the scale
   unambiguous. Preview the affected notes, octaves and cent deviations.
4. Audition, then commit or cancel.

**Result:** A quantization node targets the chosen selection; the original
analysis and layer baseline are unchanged. The scale definition, root and
tuning are stored with the operation.

### 4. Transpose

1. Select a frozen layer or partial selection.
2. Adjust a semitone control, initially centered at zero; a range such as
   -12 to +12 is convenient, with precise numeric entry available.
3. Hear the current preview without a render.
4. Commit the operation, then duplicate the layer or create a branch to
   develop a variant.

One continuous adjustment should become one undoable command, not hundreds
of history entries. The committed node records its units and amount.

### 5. Filter and select frequencies

Provide visual controls for a frequency range and top-N strongest partials,
including examples such as 0–1,000 Hz and above 4 kHz. Make it clear whether
the user is **selecting a target**, **keeping/removing partials in a
transformation**, or merely **filtering the display**. A top-20 operation
must state whether it keeps or removes those partials; ranking and tie
behavior follow the selection model.

Odd-harmonic selection needs a fundamental reference and a classification
rule. If no valid reference is available, request one or show the operation
as unavailable; do not assume advanced F0 detection. Advanced harmonic
selection may follow the initial Phase 2 filter controls.

### 6. Layer ideas

Organize frozen speech, violin, a quantized variant and a stretched variant
as named layers or variants. Rename, duplicate, reorder and select each.
Where mixing is available, mute, solo and audition combinations. In Phase 2,
multiple frozen ideas can be organized, but only one supported frozen layer
is auditioned or rendered at a time. Multiple analyses, stretch and
multi-layer sound are later capabilities unless explicitly delivered sooner.

### 7. Branch alternatives

From a committed speech freeze, create alternatives such as:

```text
Speech Freeze
  +-- Quantized
       +-- Quantized + Stretch
       +-- Quantized + Filter
```

Expose alternatives visually without duplicating files or analyses. A
duplicated layer is a layer-level variant; a named branch points to a
**project revision** and preserves the state of the whole project. Do not
present those as the same operation. Switching project branches restores
their layer heads; it reuses cached results where possible and never
re-analyzes audio. Stretch remains unavailable until implemented.

Ordinary Undo reverses the latest command. Removing an earlier quantization
while retaining a later transpose is a separate **remove/selectively undo**
action, subject to graph dependency validation. Report a dependency error
instead of silently changing a later selection or destroying a branch.

## Selection model

Users can select partials, tracks, frequency bands, time ranges, or painted
groups as supported by the current view. Selections may become transformation
targets, named regions or new layers. Show the selection's scope and count,
and distinguish selection from display visibility and audible routing.

An applied operation captures membership by default. An explicitly chosen
live rule reevaluates against its declared input; indicate this distinction
where it matters. Persistent selections and their target bindings survive
save/reload. If a target is missing or ambiguous after a graph edit or
reanalysis, show the problem and ask for an explicit correction rather than
silently choosing a replacement.

## Comparison and audition

Provide one-click comparison once a layer is selected:

- By default compare the frozen layer's **baseline** with its current
  committed transformed output using the same synthesis settings.
- Slots **A** and **B** can store explicitly selected committed versions.
  Show the names, layer and revision of both slots; a single A/B control
  switches the audible side. Storing a slot is distinct from switching it.
- A slot is a persistent reference to the selected layer output and project
  revision. Retain the referenced objects while the slot is saved; replacing
  or clearing a slot is undoable and saved with the session. If a preview is
  uncommitted, offer to commit or cancel it before storing a durable slot.
- A comparison may instead use the actual source audio and a transformed
  spectrum. Label this explicitly: source audio and synthesized material
  differ in timbre and level, and a freeze requires a defined source excerpt.
  Do not imply that the source has itself been transformed.

| Audition mode | Meaning | Availability |
| --- | --- | --- |
| Original audio | Actual recording | Phase 2, when source is available |
| Frozen synthesis | Additive rendering of one frozen layer | Phase 2 |
| Trajectory synthesis | Time-varying partial trajectories | Phase 3 |
| Original + transformed | Explicit mix, not partial replacement in source | Phase 3 or later |

Always label the mode and audible target. Do not claim instant feedback,
phase-perfect reconstruction, equal loudness, or exact synchronization when
the playback system cannot provide it. Gain, clipping and out-of-range
partial warnings must be visible.

## Rendering workflow

1. Select the intended output layer or, once mixing exists, output layers.
2. Choose **Render**; show the selected version(s) and whether the target is
   a single layer or a mix.
3. Choose WAV, sample rate and duration for a frozen result; time-varying
   material also requires a render range. Show the destination and relevant
   gain/peak policy.
4. Start a background job. Show progress, cancellation, completion and
   errors while editing remains available.

The job captures the committed project revision and settings at launch.
Later edits do not change the in-flight output. If a preview is uncommitted,
require a clear commit/cancel decision rather than exporting an unspecified
state. Phase 2 renders one frozen layer; multi-layer output is enabled only
when the renderer supports mixing. An interrupted or failed render must not
appear as a successful output file; destination conflicts require an explicit
overwrite decision.

## Interaction, accessibility and errors

- Every core action has a visible label, keyboard path and accessible name.
  Do not rely on color alone for selected partials, A/B state, mute or error
  status. Ensure focus remains understandable after creating a layer or
  opening a dialog.
- When a requested action is unavailable, state why and what can be done.
  Surface analysis, evaluation, source, device, save and render errors
  without silently falling back to another source or version.
- Cancellation leaves the prior committed state intact. Undo/redo, branches,
  and saved comparison references survive session save/reload.
- Playback cursor synchronization is an estimate when device latency is
  unknown; a frozen layer retains its source anchor independently of its
  audition clock.

## Phased capability map

| Capability | Phase 2 | Phase 3 / later |
| --- | --- | --- |
| Source playback, navigation, freeze | Supported after offline analysis | More source/analysis workflows |
| Spectrogram, frozen view, partial lines | Default heatmap when suitable data is retained; label partial-derived fallback | Richer overlays and trajectory interaction |
| Gain, filter, quantize, transpose | Frozen-layer preview, commit, undo and audition | Additional operations and automation |
| Comparison and variants | Frozen baseline/current and explicit saved A/B; layer variants and project branches | Richer comparisons and morphing |
| Layer organization | Multiple frozen ideas, single-layer audition/render | Multi-analysis layering and simultaneous mix |
| Stretch, morph, trajectory editing | Not promised; show unavailable if surfaced | Enable when their operations and renderer exist |
| Playback and output | Original, frozen synthesis, single-layer WAV | Trajectory, source-plus-synthesis, multi-layer render |

The workspace should accommodate future morphing, trajectory editing,
automation, generative processes, alternate temperaments, spatialization and
multi-analysis layering without redesigning its basic five-area structure.
This does not commit to a particular future release date or DSP method.

## Success criteria and validation

The primary first-use target is:

> From launching SPIVAC, load audio, freeze a moment, quantize it, transpose
> it, compare versions and render audio within five minutes.

Validate with first-time composers using a representative short recording on
each supported platform. Time from launch to successful rendered file,
including file selection, analysis, comparison and export. Record task
completion, time, errors, assistance requested and where users hesitate; do
not exclude analysis time from this end-to-end measure. Separately measure
the 5–15 second discovery target after the analyzed source is ready, and
measure audition latency from a parameter change to the matching audible
preview. Report distributions and failed attempts rather than treating the
targets as guaranteed.

Also verify that users can tell source audio from synthesis, display filtering
from an audible transformation, a layer variant from a project branch, and
the active preview from the committed version. A composer who cannot quickly
reach transformed sound is encountering an analysis-focused workflow, not
the intended instrument.
