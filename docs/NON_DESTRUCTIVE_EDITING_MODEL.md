# Non-Destructive Editing Model

## Purpose and scope

SPIVAC is a compositional workstation: analysis is evidence and source
material, while layers, operations, and versions represent musical intent.
This document designs how that intent is stored and evaluated; it does not
specify a UI or change the analysis engine.

The design refines the conceptual sketches in [DOMAIN_MODEL.md](DOMAIN_MODEL.md)
and [MUSICAL_OPERATIONS.md](MUSICAL_OPERATIONS.md). Where those sketches
suggest editing frozen partials in place, keeping a mutable transformation
list, or making every transformation mathematically invertible, this document
instead specifies immutable graph revisions and undoable project edits.
[The tracking contract](PHASE2_ARCHITECTURE_REVISION.md#tracking-contract)
remains unchanged.

## Invariants

1. A completed `Analysis`, its observations, and its tracked trajectories are
   immutable. Reanalysis creates a new analysis with a new identity.
2. A project revision identifies a complete, reproducible arrangement of
   layers, graph nodes, selections, and references. Editing creates a new
   revision; it does not change any previous revision.
3. Every graph node and selection definition used by a revision is immutable.
   Edits create new objects and reconnect affected descendants as needed.
4. A computed view is derived data, not the authoritative project. Evaluation
   never writes changes back into analysis or into existing graph nodes.
5. Undo reverses a **project edit**, not necessarily its mathematical effect.
   Filter, quantize, freeze, and morph can be non-invertible.
6. Track identities are evidence scoped to their saved analysis, not musical
   voices or identities guaranteed across reanalysis.

## Revised architecture

```text
AudioSource --> Analysis --> observations + tracked trajectories
                   |                    |
                   +------ immutable ---+
                            |
                            v
                 source and freeze graph nodes
                            |
         persistent selections + transformation DAG
                            |
              layers + branch / revision heads
                            |
             deterministic evaluation and cache
                            |
                  computed spectral views
                   /                  \
             comparison             export / playback*

Session owns references, revisions, command history and persistence.
* Transformed audio requires a separate synthesis/rendering capability;
  storing a graph alone does not provide it.
```

The dependency direction is intentional: an analysis backend produces
observations and trajectories; musical operations consume the domain contract,
not the backend's internal representation. The operation graph is not a
replacement for the domain model.

## Object relationships

```text
Session
  |-- AudioSource [many]
  |-- Analysis [many] --> AudioSource
  |     |-- frames / observations
  |     `-- trajectories --> observation references
  |-- GraphNode [many, immutable]
  |     |-- Source --> Analysis
  |     |-- Freeze / Extract --> input node + time / region
  |     `-- Transform --> ordered input node(s) + parameters + Selection
  |-- Selection [many, immutable] --> anchor node + membership or predicate
  |-- ProjectRevision [many] --> Layer definitions and object references
  |     `-- Layer --> current output node, baseline, metadata
  |-- WorkspaceRevision [many] --> current project revision + named branch heads
  |-- RevisionHistory --> workspace revisions + reversible command records
  `-- PlaybackState / workspace state (not source material)
```

References use stable IDs and must resolve within the session's stored object
set. A revision contains references to immutable objects, not copies of
analyses or full computed spectra.

## Layer

A `Layer` is a named compositional container, not a mutable analysis or an
FFT frame. A session revision records each layer's:

- Stable layer ID, name, optional annotation, and compositional metadata.
- Output node ID: the graph result currently used by that layer.
- Baseline node ID for a meaningful original-versus-edited comparison.
- Optional time placement and mix/routing metadata; actual mixing is future
  functionality.

For example, a layer may represent a frozen violin frame, a speech fragment,
an extracted region, or the result of a morph. Its output may be a static
spectrum or time-varying material; the result's kind is part of the node
contract. A freeze is an operation that creates a static result, not a
separately mutable copy of a frame.

Many layers may reference the same analysis, the same source node, or a shared
upstream graph. Each layer may have an ordered stack of transformations and
multiple versions. Changing one layer's output reference does not change
another layer; deliberately sharing an immutable upstream node is safe.
Updating a shared input means creating a new path and explicitly choosing
which layer heads to advance.

## Selection

A `Selection` describes **which elements** an operation targets separately
from **what** the operation does. Persistent selection definitions have an ID,
an immutable revision, an anchor node ID, a domain (static partials, temporal
observations, trajectories, or a region), and one of:

- **Explicit membership:** stable element or trajectory references captured
  against the anchor, optionally with time bounds. A painted region may be
  stored as explicit geometry in a stated coordinate system, or resolved to
  explicit members.
- **Rule:** a typed predicate with parameters and tie-breaking rules, such as
  `above 2 kHz`, `top 10 by amplitude`, or odd harmonic numbers. A harmonic
  rule also needs an explicit fundamental reference and a classification rule.

The default for an applied operation is **captured membership**: resolve the
current selection against a specified input and save the resulting IDs. This
avoids unexpectedly changing the target when an upstream amplitude or
frequency is edited. A deliberately **live rule** is also allowed: it is
evaluated against the transformation's specified input every time, so its
membership can change when that input changes. The operation stores which
mode it uses; neither mode silently turns into the other.

Transient selections may exist without being saved. A selection referenced by
a transformation must be promoted to a persistent definition as part of the
same atomic edit. Named selections can be reused. Editing a named selection
creates a new selection revision; existing operations remain bound to the old
revision unless explicitly retargeted.

Observation IDs are scoped to an analysis and frame; track IDs are scoped to
an analysis. Graph-produced elements need stable IDs as well. Identity-
preserving operations carry element IDs and provenance forward; operations
that create, merge, or split elements assign new stable IDs and record their
input provenance. A captured selection anchored upstream can target a
descendant only when the operation's identity mapping resolves it unambiguously.
Missing or ambiguous mappings are reported, not silently redirected. Reanalysis
does not automatically retarget an existing selection.

## Transformation

A `Transformation` is an immutable operation specification represented by a
graph node. Its essential metadata is:

- Stable node ID, operation kind and implementation/schema version.
- Ordered input node IDs and input/output material kinds.
- Explicit typed parameters, units, tuning references, and any required time
  ranges or interpolation rules.
- Selection revision and captured/live binding, where applicable.
- Enabled/bypass state when meaningful, provenance, and optional label.
- Seed and algorithm version for stochastic operations; dependencies on
  external assets must be identified and retained.

Unary nodes compose in input-to-output order. A transpose after quantization
acts on the quantized result, not the original. Operations apply to the
selected elements and pass through unselected elements unless their declared
semantics explicitly say otherwise. Freeze and region extraction are
structural operations; morph is multi-input. A disabled unary node may bypass
to its input. Multi-input bypass must specify which input is used; there is
no implicit default.

Parameter edits, reordering, enabling, disabling, and selection changes create
new nodes and new descendant paths. Manual frequency or amplitude edits are
explicit operations too. Non-invertible operations remain fully undoable as
project edits because the prior graph revision remains available.

## Transformation graph

| Model | Strength | Limitation |
| --- | --- | --- |
| Linear stack | Simple ordered edits and evaluation | Awkward for branches, shared material, and morphing |
| Tree | Natural alternatives | Duplicates shared inputs and cannot directly express multi-input morphs |
| DAG | Sharing, branching, multi-input operations | More complex validation, invalidation, and dependency handling |

**Recommendation: a DAG with linear layer stacks as its common case.**
Nodes reference ordered inputs; layer output IDs and named branch heads choose
which results are active. A graph may share ancestors and have multi-input
nodes, but cycles are invalid. Freeze and extract nodes can be sources for
new layers without copying audio or analysis.

Creation of a graph revision validates references, acyclicity, input arity,
material kinds, parameter bounds, and selection mappings. Removing or
reordering a node means constructing a new path, not mutating shared nodes.
If a later operation cannot be reconnected safely, the edit fails with an
explicit dependency error; it does not guess. This is especially important
for morphs, generated elements, and selections anchored to a removed node.

Evaluation traverses dependencies in topological order, evaluates selections
at their defined stage, and produces immutable computed views. Cache entries
are disposable and keyed by the complete input revisions, selection binding,
operation and version, parameters, relevant tuning/assets, and evaluation
context. A changed input therefore invalidates affected descendants, not
unrelated layers. Cache policy and granularity are implementation choices.
The same graph can be recomputed after caches are discarded.

## UndoableCommand and version history

An `UndoableCommand` is a validated, atomic **project transaction**, not a
transformation node and not an inverse DSP function. It records an ID,
description, command kind/version, and before/after **workspace revision**
IDs. Workspace revisions are immutable
snapshots of the current project revision, active branch, branch-head map,
and other undoable workspace metadata. A **project revision** contains the
musical project state, not the branch-head map. This separation lets branch
heads point to project revisions without circular references. The revision
delta references changed layer heads, graph nodes, selections, branch names,
and metadata. Large analyses and unaffected nodes are shared.
Creating a layer and its freeze node, for example, is one command.

Recommended semantics:

1. A command validates its complete proposed revision before committing it.
   On failure, neither project state nor history is changed.
2. Undo moves the current workspace revision to the command's before revision; redo
   restores its after revision. Each is atomic and restores the complete
   affected project state, not just an audible result.
3. After undo, a new edit creates a divergent workspace revision. The old redo
   path is retained in revision history, but is no longer the active linear redo
   path. Named branches or retained history can recover it; explicit branch
   choice is needed where redo has multiple possible children.
4. A named branch is a persistent reference to a project revision. Committing
   on the active branch advances that head to the new project revision; other
   branch heads stay put. Checking out a branch changes the working project
   revision and creates an undoable workspace revision. Branching is distinct
   from adding a second input to a transformation DAG.
5. Removing an earlier transformation while keeping later ones is **selective
   undo**, a new command that rebuilds the affected path and validates later
   selections and dependencies. Ordinary undo always reverses the most recent
   command. If replay is unsafe, selective undo fails explicitly and leaves
   the original revision intact.
6. Transactions group related small edits into one undo step. Long-running
   evaluation may be cancelled; a partially evaluated result is not committed
   as a successful project edit.

Persist command records, revision ancestry, current workspace revision, active redo
path, and named branch heads so undo/redo and named alternatives survive
save/reload. History is not an unlimited storage promise: explicit pruning may
remove unpinned revisions after warning, but must retain everything reachable
from the current revision, named branches, and retained undo/redo history.
Any size limits, retention policy, and command grouping remain product choices.

## Session and persistence

A `Session` is the project container for source references, immutable
analyses, graph nodes, selections, layers, revisions, command history, branch
heads, tuning/scale definitions, and project metadata. It may also record
playback and workspace preferences separately from compositional data;
transient cursor movement need not create project history.

Save the analysis data and all referenced graph objects as a self-contained
project or as durable, verified project assets. If an audio source is linked
rather than embedded, store its locator and content identity; report missing
or changed source files explicitly. A saved analysis can remain inspectable
without its original audio, but source playback or reanalysis requires the
audio. Validate all references and schema/operation versions on load.
Unknown operations or unavailable dependencies must surface as explicit
unsupported or missing-data errors, not silently bypass or alter the result.
Use atomic save/replace and retain the prior valid project on failure.

Store tuning, rules, random seeds, operation versions, source-analysis IDs,
and explicit selection membership needed to reproduce a result. Floating-point
evaluation across platforms or algorithm versions may not be bit-identical;
define a numerical tolerance and migration/version policy during
implementation. Never silently recompute an old project with different
semantics. Cache files are optional and replaceable, not project truth.

IDs, immutable revisions, and provenance provide a foundation for future
collaboration, but do not by themselves define concurrent-edit conflict
resolution, permissions, merging, or synchronization.

## Example session structure

The following is conceptual project data, not a file-format commitment.
`P0` is the empty project and `R0` its initial workspace revision; IDs are
illustrative. `P1` through `P7` are musical project revisions, while `R1`
through `R8` are command-history workspace revisions.

```text
Session S1: "Speech study"
  source A1: recording.wav, content identity H1
  analysis AN1: source A1, immutable observations + trajectories
  graph:
    N0 = Source(AN1)
    N1 = Freeze(input N0, requested 1.2 s, resolved frame F1 at t1)
    N2 = Quantize(input N1, selection SEL1, whole-tone C, A4=440 Hz)
    N3 = Transpose(input N2, selection SEL1, +7 semitones)
    N4 = Transpose(input N1, selection SEL1, +7 semitones)
  selection SEL1:
    anchor N1, captured strongest min(20, count) partial IDs
  project revisions:
    P6: layer L1 output N3, baseline N1
    P7: layer L1 output N4, baseline N1
  workspace history:
    R0 -> R1 -> R2 -> R3 -> R4 -> R5 -> R6 -> R7 -> R8
    R6: current P6, main head P6
    R7: current P7, main head P7
    R8: current P7, main head P7, variant head P6, working branch main
  active layer L1: "Frozen speech", output N4, baseline N1
  history and current revision: R8
```

`R8` records creating the `variant` branch pointing at the complete earlier
project revision `P6`; the `main` branch remains at `P7`. Branch heads refer
to project revisions, while layer outputs refer to graph nodes. `R8` is the
current workspace revision recording the branch metadata change; no new
musical project revision is needed for it. Node N3 remains
reachable through `variant` and history; the source analysis is stored once.
The anchor N1 preserves the selected partial IDs through N2 and N3. The
identity-preserving transpose in N4 can safely reuse SEL1 directly on N1.

## Workflow validation

Assume the speech recording contains at least one valid analysis frame and
that a layer's freeze creates a new layer. Each numbered workspace revision
below is a committed command; `R1` through `R7` respectively select new
project revisions `P1` through `P7` on `main`. IDs match the example.

1. **Load speech.** Create audio source `A1` and revision `R1`. Record its
   content identity and storage location.
2. **Analyze.** Create immutable analysis `AN1` with frames, observations,
   and tracked trajectories, plus source node `N0`; commit `R2`. Analysis
   parameters and backend provenance are retained with `AN1`.
3. **Freeze at 1.2 seconds.** Resolve the request to the nearest available
   frame, breaking exact ties toward the earlier frame. Reject a time outside
   the analysis range rather than silently clamping. Create freeze node `N1`
   recording both request and resolved frame/time, and layer `L1` with output
   and baseline `N1`; commit `R3`. No analysis frame is edited.
4. **Select the strongest 20.** Evaluate `N1`; rank by descending linear
   amplitude, breaking ties by stable partial ID. Capture up to 20 IDs in
   persistent selection `SEL1` anchored to `N1`; commit `R4`. If fewer than
   20 exist, capture all available and report the actual count.
5. **Quantize to whole tone.** Create `N2` on `N1` targeting `SEL1`, with a
   C-anchored 12-tone equal-tempered whole-tone scale, A4 = 440 Hz, octave
   repetition, and a documented nearest-pitch tie rule; commit `R5` with L1
   output `N2`. Those tuning choices are explicit example parameters, not
   defaults imposed on all compositions.
6. **Transpose up a perfect fifth.** Create `N3` on `N2`, targeting the same
   captured IDs, with a +7 equal-tempered semitone ratio; commit `R6` with L1
   output `N3`. Unselected partials pass through.
7. **Compare to original.** Evaluate `N1` and `N3` side by side or for a
   comparison consumer. No graph node or project revision is required.
   Hearing transformed material requires the separate rendering capability.
8. **Undo quantization while retaining transposition.** Ordinary undo here
   would remove the last edit, transposition. Instead issue a selective-undo
   command for `N2`: validate SEL1's identity mapping and create `N4`, a
   copy of the transpose specification with input `N1`; commit `R7`, with
   L1 output `N4`. `N3` and `R6` remain available. If downstream identity
   could not be preserved, this command would fail without modifying R6.
9. **Create an alternative branch.** Create named branch `variant` pointing
   to `P6`, while `main` remains at `P7`; record the branch creation in
   revision `R8`. The two versions can subsequently be explored independently.
10. **Save.** Persist `R8`, both branch heads, the history and its referenced
    objects, SEL1, graph nodes, source reference, and analysis assets.
    Saving creates no musical transformation. Reloading restores both versions
    and the retained undo/redo history.

## Future capability assessment

| Capability | Support and current weakness |
| --- | --- |
| Spectral morphing | Ordered multi-input nodes support it; correspondence, time alignment, output identities, and ambiguous selection remapping require explicit future design. |
| Automation | Time-varying parameter curves can be versioned inputs; units, interpolation, clocks, and behavior outside curve bounds remain to be specified. |
| Trajectory editing | Track references preserve temporal evidence; gaps and ambiguous tracking must remain visible, and reanalysis requires explicit remapping. |
| Layer mixing | Independent layers and time placement permit it; routing, summation, phase handling, and synthesis are not defined here. |
| Multiple analyses | Source nodes can reference different immutable analyses; sample/time alignment and source ownership need explicit semantics. |
| Generative transformations | Versioned parameters and seeds enable replay; algorithms must avoid uncontrolled external state, and generated identities need provenance. |
| Alternate temperaments | Operations reference stored tuning definitions; frequency-to-pitch rules, ties, and non-octave scales must be versioned. |
| Collaboration | Stable IDs and immutable revisions help; concurrent operations, conflict resolution, access control, and merge rules are unresolved. |
| Version history | Named heads and retained revision ancestry preserve alternatives; large histories, pruning, migration, and recovery need policy and testing. |

## Recommended implementation strategy

These are design-stage milestones, not authorization to implement now:

1. Agree on identity, immutable analysis references, material kinds, and
   persisted project-revision semantics before designing an interface.
2. Specify layer, freeze, selection binding, unary graph nodes, and graph
   validation; model simple stacks as a restricted DAG.
3. Specify transactional commands and persistent revision history, including
   ordinary undo/redo, selective undo, branching, and safe retention.
4. Add a deterministic evaluator and disposable cache; verify immutable
   source data, operation ordering, selection stability, and explicit errors.
5. Exercise the exact workflow above, including save/reload and two branches;
   test empty selections, ties, missing references, invalid graph cycles,
   unavailable operations, ambiguous rebase, and reanalysis identity changes.
6. Introduce multi-input nodes, automation, and collaboration only with
   explicit semantics for the unresolved dependencies identified above.
