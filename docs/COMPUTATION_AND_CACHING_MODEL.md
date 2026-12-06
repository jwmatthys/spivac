# Computation and Caching Model

## Goal and scope

A composer can change transformation parameters interactively without
re-analyzing audio or recalculating unrelated material. This design assumes
the immutable analysis, transformation DAG, selections, layers, revisions,
commands, and branches in
[NON_DESTRUCTIVE_EDITING_MODEL.md](NON_DESTRUCTIVE_EDITING_MODEL.md).
It is an architecture proposal, not implementation code or a claim that the
performance targets below have been measured.

The analysis backend, including Phase 2 Hungarian tracking, remains
replaceable. Analysis is performed when explicitly requested, not as a
side effect of editing, switching branches, opening a project, or a cache
miss. A missing persisted analysis is an error requiring user action, not
permission to silently analyze again.

## Object lifecycles

### Source material and derived views

```text
audio source
    | explicit analysis request + analysis settings
    v
analysis job --> completed immutable Analysis --> durable analysis asset
                  | observations + trajectories         |
                  |                                      | load chunks on demand
                  +--------------------------------------+
                                     |
                          source / freeze nodes
                                     |
selection + parameters --> immutable transformation DAG
                                     |
                       requested evaluation context
                                     v
                    immutable computed result chunks
                          |                 |
                          v                 v
                    memory cache      display / export /
                          |            optional rendering
                          v
                       eviction --> recompute from stored analysis + graph
```

Evicting a computed result does not delete the persisted analysis, graph, or
session. Evicting a resident analysis chunk unloads memory; it is reloaded
from the project asset, not regenerated from audio. Reanalysis creates a new
analysis identity and never overwrites an old analysis referenced by history.

### An interactive parameter edit

```text
committed project revision P
    | transient preview request, parameter p1
    v
ephemeral graph path --> evaluate affected outputs --> display preview p1
    | newer p2 arrives                     | superseded work
    +--> preview path p2                   +--> cancel / discard publication
             |
       accept gesture
             v
new immutable nodes + project revision P' --> one undoable command
```

Preview state is ephemeral: it does not mutate P or append a command for
every pointer movement. On acceptance, validate and commit the final graph
and revision atomically; cancellation leaves P intact. Committing may reuse
the preview result only if the committed request has the same complete
semantic key and identity/provenance semantics. Analysis never runs in this
loop.

## Immutability and ownership

| Object | Lifetime and change model | Durable? |
| --- | --- | --- |
| Audio source identity and metadata | Versioned source reference; linked file bytes are external and can change | Reference and content identity saved; audio may be embedded or linked |
| Completed analysis, frames, observations, trajectory links, parameters and provenance | Immutable within an analysis ID | Yes, as verified project assets |
| Graph nodes, operation specifications and selection revisions | Immutable; edits create new IDs and affected descendant paths | Yes, while referenced by retained revisions |
| Layers and project revisions | Layer definitions are immutable within a project revision; edits create another revision | Yes |
| Workspace revisions, branch-head snapshots and command records | Immutable snapshots/records; current workspace pointer can advance or move on undo | Yes, under the history retention policy |
| Computed spectral results, selection resolutions and indexes | Immutable per completed cache entry; derived and evictable | No; optional verified disk cache |
| In-flight jobs, progress, cache metadata and playback cursor | Mutable runtime state, never authoritative musical data | No, except explicitly saved preferences |

Durable objects remain reachable through current revisions, named branches,
or retained undo/redo history until an explicit history-pruning policy permits
removal. Cache eviction is separate from pruning project history.

## What to cache and memoize

Memoization means reuse only when the complete dependency key matches.
Recommended candidates, ordered by usefulness to interactive work:

1. **Loaded analysis chunks and frame/track lookup indexes.** Indexes can be
   rebuilt from the stored analysis; the analysis itself is authoritative.
2. **Freeze and region extraction results**, including the exact resolved
   frame and stable element provenance.
3. **Selection resolution and identity mapping.** Captured membership remains
   fixed; mapping it to an input may need recomputation. Live rules depend on
   the input values and selection rule.
4. **Transformation outputs**, especially frozen-frame results and shared or
   expensive upstream nodes. Cache per requested output scope where safe.
5. **Pitch conversion, quantization lookup tables and display summaries**, when
   measured reuse justifies them. Keys must include tuning, rounding, ranges,
   representation and other relevant settings.
6. **Optional visualization tiles and synthesized/renderer output**, as separate
   derived caches, keyed by their own inputs and rendering settings. Rendering
   is a future capability, not a prerequisite for the graph.

Original PCM, windowed frames, FFT spectra and peak candidates may be useful
transiently *during an explicit analysis job*. Do not retain all intermediate
stages by default or use them as a substitute for saving the completed
analysis. Retain them only if a measured workflow justifies their memory cost.
Saving completed derived artifacts or reusing identical analysis requests is
an optional future optimization; it must not change the explicit reanalysis
policy or erase analysis provenance.

Cheap operations need not be cached if lookup and memory cost exceed
recomputation. Reuse shared upstream results first; select further cache
targets from profiling rather than a blanket cache-every-node rule.

## Cache keys and correctness

Use a hierarchical, versioned key built from the following where relevant:

- Analysis identity **and immutable content/asset version**, including source
  and analysis provenance for source-node results.
- Node identity and immutable revision, operation kind and implementation
  version, ordered input keys, canonical parameters and units, enabled/bypass
  semantics, material kind, and output identity/provenance rules.
- Selection revision, anchor, captured/live mode, captured membership or live
  predicate, and the input revision against which it is resolved.
- Explicit scale/temperament and tuning data, reference pitch, rounding/tie
  rules, operation seed and random algorithm version, and referenced asset
  identities.
- Evaluation scope and semantics: frame/time/trajectory range, resolution,
  requested channels, boundary/halo handling, and any relevant synthesis,
  display or sample-rate settings.
- Cache schema, serialization, evaluator/numerical-compatibility version and,
  for persistent results when needed, platform-sensitive floating-point
  context.

Display-only properties such as layer names do not belong in spectral-result
keys unless an operation actually consumes them. Conversely, do not omit a
dependency simply because it is usually a default. Validate numeric inputs
and encode parameters canonically; avoid unstable floating-point text
formatting or hash-map iteration. If hashes index keys, verify full key
equality or use another collision-safe approach before reuse.

The safe initial policy keys node results by immutable node ID plus complete
dependency keys. When a path is rebuilt, semantically identical newly
identified nodes may miss the cache; that is safe. Cross-node content-based
reuse is optional and only valid when output identities, provenance, all
dependencies and observable behavior are proven equivalent. In particular,
do not reuse a generated-ID result merely because its frequencies match.

An in-memory entry is published only after a successful complete evaluation
for its exact key. If a disk cache is used, validate its version, key,
integrity and compatibility before use; discard an invalid derived cache entry
and recompute from durable project data. Missing project assets, unsupported
operations, and evaluation errors must be reported explicitly rather than
returning a partial or success-shaped result.

## Cache invalidation rules

With immutable nodes, an edit normally creates a new key: it makes old
results **inapplicable to the new revision**, not intrinsically invalid.
Old entries may still serve undo, comparison or another branch until evicted.
Only a genuinely invalid/corrupt cache entry or incompatible evaluator version
must be discarded. The following table describes what must be recomputed for
the *new request* when no matching result is already cached.

| Change | Affected computation | Reusable without recomputation |
| --- | --- | --- |
| Transpose parameter | New transpose path and downstream consumers | Analysis, freeze, selection and unchanged upstream nodes |
| Parameter in an upstream node | Changed node and dependent descendants on the affected paths | Other inputs, unrelated layers and old revisions |
| Captured selection revision / explicit retarget | Resolution and consuming nodes using the new binding, plus descendants | Prior captured memberships, upstream spectra and unrelated consumers |
| Live rule or its input values | Rule resolution and dependent outputs | The rule definition itself and unrelated nodes; retained old results |
| Enable, disable, remove, reorder, or selectively undo an operation | New path from the changed wiring onward, subject to dependency validation | Unchanged upstream nodes and old paths; no analysis |
| Freeze time or extraction region | New freeze/extraction result and descendants | Stored analysis, other freezes and independent layers |
| Tuning, scale or relevant automation | Nodes that explicitly depend on the changed definition, then their descendants | Nodes and layers without that dependency; display-only changes do not alter spectra |
| Morph input or ordered input position | Morph and descendants | Unchanged other input paths and unrelated nodes |
| Analysis settings or audio source change followed by explicit reanalysis | New analysis ID and nodes explicitly bound to it; no implicit selection retargeting | Old analysis and its graphs remain valid and addressable |
| Undo, redo, branch checkout | Only outputs for the selected revision that are absent from cache | All key-matching cached outputs, analysis and other branches |
| Rename layer, move cursor, zoom or change color map | Relevant presentation/cursor results only | Spectral graph and analysis; display tile keys may differ |
| Cache schema / evaluator semantics change | Affected incompatible derived entries | Durable source data and graph; preserve operation-version behavior or report unsupported semantics |

A new named-selection revision does not alter operations still bound to the
old revision. A global tuning setting is a dependency only of nodes that
explicitly refer to it; a node with a captured tuning definition is unchanged
unless explicitly retargeted.

## Graph evaluation strategy

1. Capture the requested project revision, layer output node, and evaluation
   context. Validate references, acyclicity, input kinds, selection bindings,
   and operation availability before evaluation.
2. Walk backward from the requested output to find required dependencies.
   Resolve only the material needed by the requested scope when each operation
   declares that doing so is semantically safe.
3. Evaluate dependencies in topological order. Reuse exact-key entries and
   deduplicate identical in-flight work. Resolve a captured or live selection
   against its declared input at the correct stage. Never recompute Hungarian
   tracking as a consequence of a transformation.
4. Evaluate changed nodes, preserving stable IDs and provenance according to
   operation contracts. Cache only successful complete results for their
   declared key and scope; expose explicit errors.
5. Publish the result only if it still matches the active request and
   revision. Older results may still populate a valid immutable cache if
   allowed by policy, but must not overwrite the current preview.

### Scope and incremental correctness

Freeze, frame-local transpose and frame-local filtering can generally evaluate
the requested frame or range only, provided their selection rules have the
same scope. A rule like “top 20 across the entire region” requires the entire
region or a correct global summary, not an independently chosen top 20 per
chunk. Global normalization likewise needs its global statistics.

Each operation must declare its dependency footprint: frame-local, bounded
time neighborhood with required halo, trajectory-wide, region/global, or
multi-input with alignment requirements. Use chunked evaluation only when the
operation's declared footprint and boundary handling preserve the same
semantics as full evaluation. Trajectory edits, morph alignment, selections
that span time, and generative or stateful operations may require broader
input, deterministic state checkpoints, or full evaluation. If the footprint
is unknown, evaluate conservatively rather than returning an incorrect
partial result. Tests must compare chunked and full results at boundaries.

### Responsiveness and cancellation

- Evaluate outside the UI thread, prioritizing the current preview and visible
  scope over background precomputation. Do not block an audio callback on
  disk I/O, locks, allocations, graph evaluation or analysis.
- Coalesce rapid parameter changes; use a monotonically increasing request
  generation and cancellation tokens. A stale completion cannot publish over
  a newer request.
- Share identical in-flight work across consumers. Cancel underlying work
  only when no live consumer needs it; a cancelled consumer must not cancel
  another branch's request.
- Bound worker concurrency and queue sizes. Publish progress and cancellation
  explicitly; do not cache incomplete chunks as complete.
- A lower-resolution preview is acceptable only if its mode is explicit and
  the final accepted/exported computation uses the requested exact semantics.
  Never silently substitute preview data for a final result.

## Branch switching, undo, and comparison

Branch heads refer to project revisions; undo/redo and branch changes move
between workspace revisions as specified by the editing model. On checkout:

1. Atomically restore the selected project revision and its layer heads.
2. Cancel or detach obsolete presentation requests; continue work still
   needed by other consumers. Guard publication with the new request generation.
3. Reuse all exact-key analysis chunks and graph results shared with the
   selected branch. Lazily evaluate missing visible or requested results.
4. Keep old-branch entries subject to the same memory budget and eviction
   rules. Do not eagerly erase them and do not assume they remain resident.
5. If required durable assets are missing or an operation is unavailable,
   report that state; do not silently substitute another branch or reanalyze.

Undo, redo, and A/B comparison use the same rules. Comparison requests both
outputs independently; shared ancestors evaluate once. Returning to a branch
after eviction can require reloading chunks and recomputing transformations,
but never a hidden audio analysis.

## Large-analysis storage and memory

Persist completed analysis once in a versioned, indexed, chunked asset with
frame/time lookup and a track-to-observation index or rebuildable equivalent.
The exact format is not yet selected. Preserve timestamps, optional phase,
stable observation IDs, track IDs, provenance, and gaps. Frame-ordered storage
supports freeze and timeline queries; track-oriented indexes or secondary
views support trajectory access without duplicating whole analyses. Small
analyses may be loaded eagerly; large ones load bounded chunks on demand.
Memory mapping is an option only if platform behavior, address-space limits,
file lifetime and error handling are validated; it is not assumed to be free.

Share immutable analysis chunks and graph results between layers, versions,
and active jobs. Use reference-counted ownership rather than cloning the
entire analysis per revision. Retain only chunks needed by active work or a
bounded cache. Account for memory still held by active readers after cache
eviction; cache eviction removes the cache's reference, not another user's.
Avoid unbounded queues, per-node copies of full timelines, and retaining
complete PCM or intermediate FFT arrays merely for editing.

Use separate budgets for resident analysis chunks, computed results,
visualization/rendering, and temporary job working memory. Track shared
allocations once and account for in-flight work and pinned data. A
size-aware LRU or segmented policy can prefer expensive, shared, recent
results; active jobs pin what they need. Enforce backpressure when pinned
data leaves insufficient headroom. Budgets are configurable implementation
policy, not correctness assumptions; disk-cache size has a separate limit.

### Illustrative estimates, not benchmarks

Assume 48 kHz audio, 2,048-sample windows, 512-sample hop, no padding, and
exactly 100 detected observations per frame. A hypothetical packed record is
32 bytes: three `f32` values (frequency, amplitude, optional-phase storage),
4 bytes of flags, an 8-byte local observation ID, and an 8-byte track ID.
This is a budgeting model, **not** a promised Rust struct layout. Units below
use MiB = 1,048,576 bytes; counts and padding vary with real data.

| Data | 60 seconds | One hour | Assumptions |
| --- | ---: | ---: | --- |
| Frames | 5,622 | 337,497 | `floor((samples - 2048) / 512) + 1` |
| Observation records | 17.16 MiB | 1,029.96 MiB | 100 per frame, 32 bytes each |
| Frame offsets | 0.043 MiB | 2.57 MiB | One 8-byte offset per frame plus sentinel |
| Decoded stereo PCM | 21.97 MiB | 1,318.36 MiB | Two channels, 32-bit samples; not needed resident for editing |
| One full derived observation copy | 17.16 MiB | 1,029.96 MiB | Same packed representation; each additional cached full result adds roughly this much |

For comparison, retaining a one-sided 1,025-bin `f32` magnitude spectrum
for every 60-second frame would add about 21.98 MiB; storing complex `f32`
bins would add about 43.96 MiB. The observation totals exclude timestamps,
track indexes, graph metadata, selections, allocator/container overhead,
temporary buffers, caches, audio decoder overhead, and phase validity encoding
beyond the hypothetical flags. Real peak counts vary, and Rust layouts may
include padding. Measure actual allocated and resident memory on representative
speech and longer files before selecting budgets or formats.

## Rust recommendations

- Model immutable project objects and identifiers with strongly typed IDs.
  Use `Arc` for shared immutable chunks and graph nodes, with explicit
  ownership of assets; avoid cloning full vectors per revision.
- Use indexed chunk storage with slice-based access and explicit lifetimes or
  owned shared chunk handles. Consider structure-of-arrays or packed records
  only after measuring access patterns and layout; maintain stable IDs and
  provenance regardless of representation.
- Separate pure evaluator interfaces from storage, scheduling, and Tauri
  transport. Operations declare dependency footprints and result kinds so a
  scheduler can safely request ranges. Keep Hungarian tracking in analysis,
  not in transformation evaluation.
- Prefer bounded worker pools and message passing for jobs. Protect shared
  cache maps briefly; do not hold locks while computing, doing I/O, or invoking
  callbacks. Use single-flight coordination per complete key, cancellation
  and request-generation checks.
- Use checked sizes and ranges, explicit error types, schema versions and
  integrity checks. Reject malformed or unsupported project data visibly.
  Do not depend on process-global mutable tuning or random state.
- Keep cache policy behind a replaceable interface and treat caches as
  disposable. Profile before adopting parallelism, memory mapping, persistent
  caches, alternate FFT backends, or more elaborate indexing.

## Verification and performance measurement

Before setting hard latency targets, benchmark on representative supported
platforms with a frozen frame, a multi-minute speech analysis, long trajectory
selections, and multiple branches. Measure p50/p95 preview latency, cache hit
rate, bytes resident/allocated, peak in-flight memory, and number of analysis
job starts. Distinguish cold disk load, cold graph evaluation, warm cache,
and rapid superseding requests.

Required correctness checks:

- A parameter edit, preview, undo, redo, branch switch, and cache eviction
  start **zero** analysis jobs; a missing analysis produces an explicit error.
- A changed upstream result recomputes all affected descendants, while
  unrelated layers and matching branch results remain reusable.
- Captured and live selections behave differently as specified; changes to
  tuning, seeds, operation version, or evaluation scope cannot cause stale hits.
- Cached and uncached results agree under the declared numerical tolerance;
  chunked and full evaluation agree at selection and time boundaries.
- Rapid requests and branch switches cannot publish stale results; cancelling
  one consumer does not cancel another's shared work.
- Save/reload, cache loss, and forced eviction preserve project and history;
  malformed assets and unsupported operations surface errors.
- Memory remains within the chosen budget plus explicitly measured pinned and
  in-flight headroom. Any additional cost of an active request is observable,
  not silently excluded from accounting.
