# Session File Format

## Status and scope

This document specifies **SPIVAC Session Format 1.0**, a proposed portable
project format. It is a design specification, not an implementation or a
claim that existing sessions already use it.

The format preserves the non-destructive model in
[NON_DESTRUCTIVE_EDITING_MODEL.md](NON_DESTRUCTIVE_EDITING_MODEL.md), the
cache rules in [COMPUTATION_AND_CACHING_MODEL.md](COMPUTATION_AND_CACHING_MODEL.md),
the playback model in [RENDERING_AND_PLAYBACK_MODEL.md](RENDERING_AND_PLAYBACK_MODEL.md),
and the comparison-slot behavior in [UI_WORKFLOW_SPEC.md](UI_WORKFLOW_SPEC.md).
Analysis remains immutable and Hungarian track identities remain scoped to
their analysis. Neither an analysis cache miss nor opening a session triggers
reanalysis.

**MUST**, **MUST NOT**, **SHOULD** and **MAY** describe format requirements.
Version 1.0 defines the core kinds below, including track correspondence and
spectral region matching.
Other future operation, selection, renderer and asset kinds require
separately versioned specifications.

## 1. Container

A session is a single ZIP64-compatible ZIP archive with the extension
`.spivac`. It contains:

```text
manifest.json                              required
analyses/<analysis-id>/chunk-<number>.jsonl  zero or more
audio/<source-id>/<filename>                 optional embedded source audio
```

`manifest.json` is UTF-8 JSON. Analysis chunks are independent UTF-8 JSON
Lines entries: one complete frame object per line, each line terminated by
LF, including the last. JSON entries MUST NOT have a byte-order mark.
Use ZIP methods **stored** or **deflate**, no archive encryption and no
duplicate entry names. ZIP64 is permitted. Files are individual ZIP entries
so a reader can load a selected analysis chunk without extracting the entire
archive. A writer SHOULD group frames into reasonably sized chunks, such as
256 consecutive frames; chunk size is not part of musical semantics.

Entry names use `/`, are relative, and MUST NOT contain empty, `.` or `..`
segments, backslashes, a leading slash, drive prefixes, or NUL. Only paths
declared by the manifest are authoritative. Ignore undeclared entries; never
extract an archive entry to a path derived from untrusted names without
validating containment and file type. A reader MAY reject excessive entry
counts, sizes or compression ratios, but MUST report the reason.

Every declared embedded asset has a byte count and SHA-256 digest of its
**uncompressed entry bytes**, represented by 64 lowercase hexadecimal
characters. ZIP CRC is not a substitute. Validate the digest and byte count
when the asset is loaded, and report corruption. The manifest itself is
protected by the container's CRC but does not contain a self-referential hash.
SHA-256 detects mismatches; it does not authenticate the author.

## 2. Encoding and common conventions

- JSON objects MUST NOT contain duplicate keys. Arrays preserve order.
- Numbers MUST be finite; JSON `NaN` and infinities are invalid. Integer fields
  are exact integers in the range 0 through 9,007,199,254,740,991 unless a
  smaller range is specified. Readers MUST NOT round an integer silently.
- Seconds are finite decimal JSON numbers; audio samples and frames use
  zero-based integer indexes. Frequencies are positive Hz, amplitudes are
  non-negative linear values under the recorded amplitude convention, and
  phases are radians. A `null` phase means unknown, not zero.
- IDs are case-sensitive strings matching `[a-z][a-z0-9_-]{0,63}`. Object
  IDs are unique across the manifest's object registries; observation and
  track IDs are unique **within their analysis**, and branch IDs within their
  workspace snapshot. IDs are references, not array positions or filenames.
- Timestamps ending in `_at` use RFC 3339 with an explicit UTC offset.
  Musical timestamps ending in `_seconds` are relative to the analysis/source
  timeline, not wall-clock dates.
- Optional fields listed with a default MAY be omitted and have exactly that
  default. `null` is allowed only where explicitly specified. Missing required
  fields, invalid types, unrecognized enum values and unresolved required
  references are errors, never implicit defaults.
- Readers MUST preserve the semantic value of finite numbers on round-trip;
  formatting, key order and whitespace are not significant. No byte-for-byte
  JSON formatting preservation is required for supported documents.

All objects MAY carry an `extensions` object, default `{}`, whose keys are
reverse-domain identifiers such as `org.example.feature`. Values are JSON.
An extension cannot override a core field. A writer MUST preserve unrecognized
extensions without interpreting them; an extension required to interpret
musical data must instead use a separately versioned core kind or a future
format version. Unknown non-extension fields in 1.0 require the
forward-compatibility behavior in section 12.

The UI stores deleted material IDs in the session extension
`spivac.ui.deleted_materials`. This removes them from the material browser
without pruning analysis, graph, or history data needed by other materials.
Readers that do not recognize this extension may show those materials again.

## 3. Manifest

Top-level fields:

| Field | Type | Meaning |
| --- | --- | --- |
| `format` | string | Exactly `spivac-session`. |
| `version` | object | `major` = 1, `minor` = 0 for this specification. |
| `session` | object | Required `id`, `name`, `created_at`, `modified_at`. |
| `sources` | array | Source records, section 4. |
| `analyses` | array | Immutable analysis records, section 5. |
| `correspondence_sets` | array, optional; default `[]` | Persisted track relationships between distinct analyses, section 6. |
| `region_matches` | array, optional; default `[]` | Persisted summaries linking two analyses through a correspondence set, section 6. |
| `nodes` | array | Immutable graph nodes, section 6. |
| `selections` | array | Immutable selection revisions, section 7. |
| `layer_revisions` | array | Immutable layer definitions, section 8. |
| `project_revisions` | array | Immutable musical project snapshots, section 9. |
| `workspace_revisions` | array | Immutable branch/slot snapshots, section 9. |
| `commands` | array | History edges, section 9. |
| `history` | object | Current workspace and active undo/redo paths, section 9. |
| `playback` | object or null | Optional saved preferences; `null` if absent, section 10. |

All registries may be empty except `project_revisions` and
`workspace_revisions`, which contain at least an initial empty project and
workspace. The `history.current_workspace` reference is required. A project
may therefore be saved before any audio is opened.

## 4. Audio sources

Each source record has required `id`, `name`, `sample_rate_hz` (positive
integer), `channels` (positive integer), `duration_samples` (non-negative
integer), `sha256` (digest of the original audio file bytes), and `location`.
The duration is measured at the source sample rate. Sample-accurate seeking
depends on the decoder; metadata is not a guarantee of decoder behavior.

`location` is one of:

- Embedded: `{"kind":"embedded","path":"audio/...","byte_length":N}`. The
  path names a ZIP entry; the source record's digest verifies its bytes.
- Linked: `{"kind":"relative","uri":"audio/speech.wav"}`. This is a relative
  URI-reference resolved against the directory containing the `.spivac` file.
  URI path components use UTF-8 percent encoding, not OS-specific separators.
- Linked: `{"kind":"absolute_file","uri":"file:///..."} `. This is an
  absolute `file` URI. Network URLs are not permitted in 1.0.

Percent-encoded path separators are not permitted. URI references must not
contain encoded path-separator characters because they can alter
path-component boundaries after decoding. This includes percent-encoded `/`
and `\`, regardless of hexadecimal letter case. Path components are
segmented before percent-decoding; decoding MUST NOT introduce separators.

Relative links may point outside the session directory, but are untrusted:
applications MUST disclose/authorize access according to their platform and
user-consent policy. Saving an absolute link should warn that it is not
portable. Embedding the source is optional; the completed analysis is not.
On source access, verify bytes against `sha256`. Missing, inaccessible or
changed source audio is an explicit relink/error state, not permission to
substitute a different recording or analyze it automatically. Relinking MUST
verify the expected identity; adopting changed audio creates a new source and,
if requested, a new analysis.

## 5. Immutable analyses and chunks

Each analysis record contains:

| Field | Type / requirement |
| --- | --- |
| `id`, `source_id` | Analysis ID and existing source ID. |
| `backend` | Object with non-empty `id` and `version` strings. |
| `parameters` | JSON object recording actual backend parameters, including tracking configuration, not assumed defaults. |
| `amplitude_convention` | Non-empty string identifying how amplitudes are scaled; `relative` is permitted but does not imply PCM calibration. |
| `timing` | Object with `sample_rate_hz` and `frame_reference` (`start`, `center`, or `explicit`); `source_offset_seconds` is a number or `null` when unknown. |
| `frame_count` | Non-negative integer. |
| `track_ids` | Array of unique analysis-scoped track IDs. |
| `chunks` | Ordered array of chunk descriptors. |

The source offset maps analysis time zero to source time; `null` means
alignment is unknown. `sample_index` below is relative to the analysis sample
rate and `frame_reference`, not necessarily a source-file sample index.
The backend and parameters provide provenance; consumers do not need that
backend installed to inspect stored observations.

Each chunk descriptor has `path`, `first_frame`, `frame_count`, `byte_length`
and `sha256`. Paths MUST be under `analyses/<analysis-id>/` and unique.
Descriptors cover exactly `[0, analysis.frame_count)` without overlap or gaps,
in ascending order; each descriptor has a positive `frame_count`, and an
empty analysis has no chunks. Frame indexes are
contiguous across chunks. All referenced chunks are required durable project
data, not caches.

Each JSONL frame object contains:

- `frame_index`: index matching the chunk's declared range.
- `sample_index`: non-negative analysis-sample index at the recorded
  `frame_reference`.
- `timestamp_seconds`: finite, non-negative analysis time.
- `observations`: array of zero or more observations.

Frames are ordered by index and timestamps MUST be non-decreasing. Each
observation contains `id`, positive finite `frequency_hz`, non-negative
finite `amplitude`, `phase_radians` (finite number or `null`) and `track_id`
(declared track ID or `null`). Observation IDs are unique throughout an
analysis. A track has at most one observation in a frame; its ordered
trajectory is reconstructed from the frame timestamps and track IDs. Gaps are
preserved by absent observations, not synthetic samples. Track IDs are
inferred evidence, not guaranteed voices; IDs have no implied meaning across
analyses. A separate track index is rebuildable and not required for
correctness.

For efficient loading, validate the manifest first and verify chunks lazily
before exposing their data. A full integrity check MAY scan all chunks.
An unread or missing required chunk is not an empty frame and MUST be reported
when requested. Loading stored data MUST NOT start an analysis job.

## 6. Transformation graph serialization

Each node has required `id`, `kind`, integer `kind_version`, `inputs` (ordered
node-ID array), `enabled` (boolean), `output_kind` (`temporal`, `static`,
`correspondence`, or `region_match`), and `params` (object). All node IDs
referenced by the retained session must exist, and the graph MUST be acyclic. A node is
immutable: editing it creates a new node ID and, as needed, new descendant
paths.

Version 1.0 defines these node kinds, all with `kind_version: 1`:

| `kind` | Inputs and output | Required `params` |
| --- | --- | --- |
| `source` | No inputs; `temporal` | `analysis_id` |
| `freeze` | One temporal input; `static` | `requested_seconds`, `resolved_frame_index`, `resolved_seconds`, `resolution: "nearest_earlier_on_tie"` |
| `transpose` | One input; same output kind | `unit` (`hertz`, `ratio`, `semitones`, `cents`), `amount`, `selection_id` |
| `frequency_transform` | One input; same output kind | `mode` (`additive`, `multiplicative`, `multiplicative_around_pivot`, `exponential`, `invert` and its mode-specific parameters), `selection_id` |
| `harmonic_stretch` | One input; same output kind | positive `fundamental_hz`, positive `ratio`, `selection_id` |
| `extract_region` | One temporal input; `temporal` | inclusive `time_start_seconds`, `time_end_seconds`, `min_frequency_hz`, `max_frequency_hz` |
| `gain` | One input; same output kind | non-negative `multiplier`, `selection_id` |
| `filter` | One input; same output kind | `mode` (`keep_selected` or `remove_selected`), non-null `selection_id` |
| `quantize` | One input; same output kind | `base_hz`, `period_ratio`, `degrees_cents`, `tie` (`lower`), `selection_id` |
| `quantize_to_scale` | One input; same output kind | `root_frequency_hz`, `scale`, non-negative `tolerance_cents`, `selection_id` |
| `set_frequency` | One input; same output kind | positive `frequency_hz`, non-null `selection_id` |
| `set_amplitude` | One input; same output kind | non-negative `amplitude`, non-null `selection_id` |
| `create_correspondence` | Two temporal source inputs from distinct analyses; `correspondence` | `correspondence_set_id`, `max_mean_frequency_difference_hz`, `max_duration_ratio` |
| `create_region_match` | Two temporal source inputs and their correspondence node; `region_match` | `region_match_id`, `correspondence_set_id` |
| `create_spectral_morph` | Two temporal source inputs and their persisted region-match node; `temporal` | `region_match_id`, finite `morph_amount` in `[0, 1]` |

`selection_id` is an existing selection revision ID or `null`, where `null`
means all elements. For a disabled unary transform of unchanged material kind,
the output is the unchanged input. `source` and `freeze` MUST be enabled;
freeze cannot bypass a temporal input as if it were a static output.

Transpose adds `amount` in Hz, multiplies by `amount` for ratio, or multiplies
by `2^(amount/12)` for semitones and `2^(amount/1200)` for cents. Ratio MUST
be positive, and any resulting non-positive or non-finite frequency is an
explicit evaluation error. Gain multiplies amplitude. Set operations apply
the specified value to selected elements. Filter keeps or removes the
selected elements according to `mode`; it does not change retained values.
All these operations preserve the identities of retained elements.

Frequency transform's `multiplicative` mode multiplies by its positive `ratio`.
`multiplicative_around_pivot` requires positive `ratio` and non-negative
`pivot_hz`, and computes `pivot_hz + (frequency - pivot_hz) * ratio`.
`exponential` requires a positive `exponent` and non-negative `pivot_hz`.
For a positive pivot it computes `pivot_hz * (frequency / pivot_hz)^exponent`;
for zero it computes `frequency^exponent`. Results must be finite and
positive. Existing positive-pivot exponential and `multiplicative` nodes retain their original semantics;
older implementations that do not recognize `multiplicative_around_pivot`
or zero exponential pivots cannot open sessions containing those values.

For quantization, `base_hz` MUST be positive, `period_ratio` MUST be greater
than 1, and `degrees_cents` MUST be a non-empty, strictly increasing array
starting at zero, with each degree less than `1200 * log2(period_ratio)`.
The candidate frequencies are `base_hz * period_ratio^k * 2^(d/1200)` for
integer `k` and each listed degree `d`. Choose the closest in absolute cents;
an exact tie chooses the lower frequency. Storing the full tuning avoids
depending on a mutable named scale. Quantization applies to the target
selection and preserves element IDs.

Freeze resolves the requested time against the ordered frames of its
temporal input using the stated rule; ties choose the earlier frame.
If frames share the same timestamp, the lowest frame index wins.
The request MUST fall within the input's available time range. Persist the
resolved frame index and timestamp and verify they still match the immutable
input; mismatches are errors, not an invitation to select a different frame.
Freeze exposes the input frame's observation identities.

`create_correspondence` MUST be enabled and take two direct `source` node
inputs for different analyses. Its output kind is `correspondence`; it does
not modify either input analysis. `correspondence_set_id` is the ID of the
persisted result in the top-level `correspondence_sets` registry. The mean
frequency gate MUST be finite and non-negative. The duration-ratio gate MUST
be finite and at least `1`.

For each track with observations, compute arithmetic mean frequency,
frequency range (`max - min`), and duration (`last_timestamp - first_timestamp`).
Two tracks are admissible only when their mean-frequency difference is within
`max_mean_frequency_difference_hz` and the larger duration divided by the
smaller duration is within `max_duration_ratio`. Two zero-duration tracks
have ratio `1`; one zero-duration and one non-zero-duration track are
inadmissible. The deterministic Hungarian assignment maximizes admissible
pair count and then minimizes the sum of these normalized costs:

```text
mean_cost = mean_frequency_difference / max_mean_frequency_difference_hz
range_cost = abs(source_range - target_range) / max(source_range, target_range)
duration_cost = (duration_ratio - 1) / (max_duration_ratio - 1)
pair_cost = mean_cost + range_cost + duration_cost
```

When a mean-frequency gate is zero, admissible equal means have `mean_cost`
zero. When the duration-ratio gate is one, admissible equal durations have
`duration_cost` zero. If both frequency ranges are zero, `range_cost` is
zero. Unmatched tracks are valid; inadmissible pairs MUST NOT be forced.

### Persisted correspondence sets

`correspondence_sets` is an optional top-level array whose default is empty.
Each record contains:

| Field | Requirement |
| --- | --- |
| `id` | Globally unique correspondence-set ID; MUST equal the ID referenced by its creating graph node. |
| `correspondence.source_analysis_id` | Existing source analysis ID. |
| `correspondence.target_analysis_id` | Existing analysis ID, different from the source analysis. |
| `correspondence.matches` | Array of one-to-one track matches; unmatched tracks are omitted. |
| `max_mean_frequency_difference_hz` | Finite, non-negative gate matching the graph operation. |
| `max_duration_ratio` | Finite gate of at least `1`, matching the graph operation. |

Each match contains `source_track_id`, `target_track_id`, and finite
`confidence_score` in `[0, 1]`. Track IDs MUST exist in their respective
analyses; a source or target track MUST NOT appear more than once in a set.
Confidence is descriptive normalized-cost metadata, computed as
`1 - pair_cost / 3`; it is not a probability or a claim that tracks are
identical or musically equivalent. The set MUST reference the two analyses
and gates of its `create_correspondence` graph node. Correspondence records
are session data and do not require reanalysis.

`create_region_match` MUST be enabled and take three inputs in order: direct
source nodes for the source and target analyses, followed by the
`create_correspondence` node for the referenced persisted set. The analyses
and references MUST agree, and the set MUST exist in `correspondence_sets`.
Its output kind is `region_match`; it does not modify either analysis or the
correspondence set.

`create_spectral_morph` MUST be enabled and take three inputs in order:
different direct analysis source nodes, followed by the `create_region_match`
node for the referenced persisted RegionMatch. The RegionMatch's ordered
analysis IDs MUST match the morph's source nodes. Its output kind is
`temporal`; evaluation materializes a new standalone Analysis, which can be
added to the `analyses` array and used by a new `source` node.

### Persisted region matches

`region_matches` is an optional top-level array whose default is empty. Each
record contains:

| Field | Requirement |
| --- | --- |
| `id` | Globally unique region-match ID; MUST equal the ID referenced by its creating graph node. |
| `source_analysis_id`, `target_analysis_id` | Distinct existing analyses matching the correspondence set. |
| `correspondence_set_id` | Existing correspondence-set ID referenced by the graph operation. |
| `track_correspondences` | Exact ordered track-pair references from the correspondence set; source and target track references MUST each be unique. |
| `matched_track_count` | Number of track-pair references. |
| `unmatched_source_track_count`, `unmatched_target_track_count` | Declared track count in that analysis minus matched-track count. |
| `statistics` | Required region-match statistics described below. |

`statistics.average_frequency_difference_hz` is the mean absolute difference
between matched tracks' arithmetic mean frequencies.
`statistics.average_duration_ratio` is the mean of each matched pair's
larger-to-smaller track-duration ratio; two zero-duration tracks have ratio
`1`. These averages MUST be `null` when there are no matched tracks and finite
non-negative values otherwise (duration ratio at least `1`).
`statistics.matched_duration_seconds` is the sum, over matched pairs, of the
shorter track duration. `statistics.matched_observation_count` counts
observations belonging to matched tracks in both analyses. With no matches,
duration and observation count MUST both be zero. These measures are
descriptive, not confidence scores.

The region match MUST agree with its creating graph node and correspondence
set, including analysis IDs, pair references and counts. Empty analyses and
fully unmatched analyses are valid. Persisted region matches are relationship
data: they do not contain or alter observations and do not require source
audio or reanalysis. The implemented spectral morph operation consumes a
persisted RegionMatch and uses its recorded track-pair references without
recomputing correspondence.

### Persisted spectral morph analyses

Spectral Morphing does not introduce another relationship registry. Its output
is a normal immutable analysis in `analyses`, with a `spivac.spectral_morph`
backend and a `spectral_morph` parameter object recording source and target
analysis IDs, RegionMatch ID, morph amount, and the alignment method.
Observations and tracks receive new IDs; the source and target analyses remain
unchanged. Endpoint results preserve the selected input's timing metadata;
intermediate results use the source analysis timing metadata and sample rate.
Both inputs MUST use the same amplitude convention.

At `morph_amount` 0 or 1, the output copies the selected input's frame and
observation data, replacing IDs. For intermediate values, matched tracks are
aligned by normalized observation position and resampled linearly to the
larger of the two observation counts. Frequency, amplitude, and timestamps
are linearly interpolated. Unmatched tracks and untracked observations fade
by their respective source or target weights. Intermediate phase values are
`null`; phase is not interpolated. Output frame timestamps are the ordered
union of input frame timestamps and interpolated timestamps, with equal
timestamps sharing a frame. Sample indices are rounded from each timestamp
at the source sample rate for intermediate results. Endpoints retain the
selected input's sample indices and timing metadata.

The resulting analysis uses the ordinary chunk encoding, save/load, and
`verify_all()` integrity rules and does not require the source audio or
reanalyzing either input.

Operations not listed above—including automation and generators—are future
kinds, not implied support in a 1.0 reader. A reader
that does not understand a kind or version MUST NOT bypass it or replace it
with silence.

## 7. Selection serialization

Each immutable selection revision has `id`, `name`, `anchor_node_id`,
`domain` (`observations` or `tracks`), `mode` (`captured` or `live`), and
`definition`. A `captured` definition contains `members`; a `live` definition
contains a `rule`. A transform points to the immutable selection revision,
not to a mutable current selection. The definition is resolved in the
context of the transform's input and the declared anchor.

For captured selections, `members` is an array of unique references:

- Observation: `{"kind":"observation","analysis_id":"an1","observation_id":"obs1"}`.
- Track: `{"kind":"track","analysis_id":"an1","track_id":"track1"}`.

References MUST match the selection domain and a declared analysis. The
selected identities must resolve against the anchor, and the identity mapping
to the consuming input must be unambiguous. Captured membership is never
recomputed by ranking the new input. A captured track selection targets
observations belonging to those tracks on the consuming input's timeline;
untracked observations are not selected by a track reference.

Version 1.0 live rules have a `kind` and required `version: 1` alongside
the fields below:

| Rule | Required fields and semantics |
| --- | --- |
| `frequency_range` | `min_hz`, `max_hz`; inclusive bounds, `0 <= min_hz <= max_hz`. Evaluate the current input values. |
| `time_range` | `start_seconds`, `end_seconds`; inclusive bounds, `0 <= start_seconds <= end_seconds`, on the input's recorded analysis timeline. |
| `top_n` | positive integer `count`; descending current linear amplitude per frame, ties by `(analysis_id, observation_id)` in lexicographic order. If a frame has fewer, select all. |
| `painted_region` | `vertices`: at least three `[time_seconds, frequency_hz]` pairs forming a polygon in linear time/Hz coordinates. Time is non-negative; frequency is positive. Use the even-odd fill rule; points on an edge are included. |
| `harmonic_parity` | positive `fundamental_hz`, `parity` (`odd` or `even`), non-negative `max_deviation_cents`. For each frequency use the closest positive integer harmonic in absolute cents, breaking ties toward the lower integer; select it only if its parity matches and deviation is within the limit. |

These rules require `domain: "observations"`; they apply to the consuming
input's observation values and timestamps. `top_n` ranks the complete input
frame, not merely a requested viewport or chunk. A static freeze uses its
resolved source-frame timestamp. A rule's membership MAY change as its input
changes. Global-region ranking, generated element IDs and richer trajectory
selections require versioned future definitions. An unsupported rule MUST be
reported, not interpreted as an empty selection.

A saved named region in 1.0 is a named selection revision. A transient
selection need not be saved, but any selection referenced by a node MUST be
persisted. Editing a named selection creates another revision ID; existing
nodes continue to reference their original selection.

## 8. Layer serialization

Each `layer_revisions` entry is immutable and contains:

| Field | Meaning |
| --- | --- |
| `id` | Unique layer-revision ID. |
| `layer_id` | Stable logical layer ID, shared only by revisions of that layer. |
| `name` | User-facing name. |
| `output_node_id` | Current graph output. |
| `baseline_node_id` | Graph output used as the layer's baseline. |
| `visible` | Boolean display visibility. |
| `muted`, `solo` | Booleans for future/available audio routing; they MUST NOT be confused with `visible`. |

Both graph nodes MUST exist. A layer revision references nodes and does not
embed computed spectra or copy analyses. Muted/solo states may be stored even
when the current renderer cannot mix layers; the application must not claim
that unsupported routing has been auditioned. Time placement and richer
routing require a future versioned extension.

## 9. Project revisions, branches, slots and history

### Project revisions

Each `project_revisions` entry contains `id`, ordered `source_ids`,
`analysis_ids`, ordered `layer_revision_ids`, and `selection_ids`. All
references must exist; a project revision cannot contain two revisions of the
same logical `layer_id`. Layer array order is stack order. Other referenced
objects may be shared with another project revision or reachable through
graph nodes, comparison slots or history.

### Workspace revisions and branches

Each `workspace_revisions` entry contains:

- `id` and `project_revision_id`.
- `active_branch_id` (branch ID or `null`).
- `branches`: array of `{"id","name","head_project_revision_id"}`.
- `comparison_slots`: object with exactly `A` and `B`, each a slot or `null`.

Branch IDs and names are unique within that workspace snapshot. Each head
references an existing project revision. If an active branch is present, its
head MUST equal `project_revision_id`; a workspace without an active branch
is a detached project revision. Branch heads refer to **project** revisions,
not workspace revisions, preventing circular references.

A non-null comparison slot has `project_revision_id`, `layer_revision_id`
and `output_node_id`. The layer revision MUST belong to the referenced
project revision, and the node MUST equal that layer revision's output node.
The referenced project and graph remain durable while the slot is retained.
When a slot is stored, replaced or cleared, create a new workspace revision
and command; earlier workspace revisions retain their earlier slot values.
Uncommitted previews are not valid slot targets.

### Command history

Each `commands` entry has `id`, `kind`, `kind_version` (positive integer),
`description`, `created_at`, `before_workspace_id` and `after_workspace_id`.
The endpoints MUST exist and differ. A workspace revision has at most one
incoming command; history edges form an acyclic directed graph. A command
records a reversible workspace transition; no full analysis copy or inverse
DSP operation is required. `kind` and description are history metadata:
restoration uses the exact referenced snapshots, not replay of executable
command code.

`history` has required `current_workspace`, `undo` and `redo` arrays of
command IDs. In each array the **last** element is the next action. For
undo, starting at `current_workspace`, each command traversed from last to
first MUST have `after_workspace_id` equal to the current position and moves
to its `before_workspace_id`. For redo, starting at `current_workspace`, each
command traversed from last to first MUST have `before_workspace_id` equal
to the current position and moves to its `after_workspace_id`. This records
the chosen active redo path; other history edges remain available as retained
history or branch alternatives.

On save, preserve every object reachable from the current workspace, its
branch heads and comparison slots, retained undo/redo paths, and any other
retained history edge. Any explicit pruning must warn and must not remove
those roots. Normal save MUST NOT discard redo, alternative history or
comparison slots. Branching after undo changes the active redo path but does
not silently erase retained history.

## 10. Playback state

`playback` is `null`, or an object whose fields are all required:

| Field | Type / meaning |
| --- | --- |
| `mode` | `original`, `frozen`, `trajectory`, or `original_plus_transformed`. |
| `source_id` | Source ID or `null`. |
| `layer_id` | Logical layer ID or `null`. |
| `cursor_seconds` | Non-negative number; a saved preference, not history. |
| `loop` | `null` or `{"start_seconds":number,"end_seconds":number}` with `0 <= start < end`. |
| `speed` | Positive finite number; a preference, not a promise that every mode supports it. |
| `comparison_side` | `A`, `B`, or `null`. |

Non-null IDs must resolve in the current project. `original` requires
`source_id`; `frozen` and `trajectory` require `layer_id`;
`original_plus_transformed` requires both. Playback-mode support is a renderer
capability, not a file-format guarantee. Unsupported modes are reported and
remain saved; they are not silently replaced.

On load, restore preferences and cursor if valid but always start **stopped**.
Never serialize an active device handle, device buffer, running render job,
oscillator phase, cached audio or “currently playing” state as authoritative
session content. Explicit versioned render presets may be added by a future
format; an exported WAV is an external artifact, not required session data.

## 11. Cache policy and persistence summary

| Data | Policy |
| --- | --- |
| Session metadata, source identities, all referenced completed analyses and chunks | Required durable data. Source **audio bytes** are embedded or linked. |
| Graph nodes, selections, layer/project/workspace revisions, branches, A/B slots, retained history | Required durable data. |
| Playback preferences and cursor | Optional; `playback: null` if not saved. Load stopped. |
| Current uncommitted preview, in-flight jobs, device state | Never authoritative; discard on close. |
| Analysis lookup indexes, computed graph results, selection resolutions, visualization tiles, render plans and audio blocks | Recomputable caches, never required to open or reproduce the project. |
| Spectrogram magnitude summary | Optional retained derived asset in a future separately specified format. If absent, do not mislabel a partial-only view as a full spectrogram or reanalyze silently. |

Format 1.0 does **not** embed persistent caches. Implementations MAY maintain
an external, disposable cache, but it MUST be safe to delete. Cache entries
must carry the full versioned dependency key, integrity information and
compatibility context described in the caching model. A stale, missing or
corrupt cache is discarded and recomputed from durable project assets.
Missing required analysis data is an error, not a cache miss to be filled by
audio reanalysis.

## 12. Compatibility, migration and preservation

- `major` changes for incompatible meaning or structure; `minor` may add
  backward-compatible optional features. Node kinds and selection rules have
  independent semantic versions. The application version is not the format
  version.
- A 1.0 reader MUST reject an unknown major version as unsupported without
  overwriting the original. For a newer minor version, an unknown core field,
  kind, rule, asset or semantic version, it MAY inspect known data in a
  clearly labeled read-only mode if integrity can be established. It MUST NOT
  silently skip an unknown node, erase unknown data on save, or claim the
  full project was evaluated correctly.
- Supported unrecognized `extensions` are preserved as JSON values. If an
  implementation cannot preserve all unknown data losslessly, it MUST keep
  the file read-only. Copying an archive byte-for-byte is not an edit.
- Migrations are explicit version-to-version steps. They MUST preserve source
  analysis, stable IDs, graph ordering, selection membership, comparison
  slots, branch heads and retained history, or report that faithful migration
  is impossible. A changed operation meaning requires a new kind version or
  an explicitly validated migration, not reinterpretation under the same ID.
- Write a migrated project to a new temporary file, validate it completely,
  and only then replace the destination atomically where supported. Preserve
  the original on failure; offer a backup or separate destination. Never
  overwrite the only valid project with a failed migration.
- Reproducing numerical output across architectures may require an explicit
  evaluator compatibility policy and tolerance. Schema compatibility does
  not imply bit-identical floating-point synthesis.

## 13. Save, load and error behavior

**Save:** capture a consistent current workspace, all retained history and
referenced immutable objects. Validate references and graph/history cycles;
write a complete temporary archive in the destination directory, flush and
close it, validate required entries and checksums, then atomically replace
the target where the platform supports it. If atomic replacement is not
available, use a platform-safe strategy that preserves the previous valid
file and report failure. Do not silently drop history to save space.

**Load:** validate the ZIP structure, manifest encoding, version, required
fields, ID uniqueness, graph/history acyclicity, history paths, object
references and declared asset metadata. Load analysis chunks lazily with
byte-length and digest checks. A source may be unavailable while stored
analyses remain usable; report that state. Corrupt required project data,
unknown required semantics and missing analysis chunks must not be presented
as a successfully reconstructed project.

For responsive large projects, the manifest and ZIP directory are loaded
first, not all analysis chunks. Streaming chunks is supported by the
independently addressable entries. Saving may copy unchanged verified entries
without decoding them, provided their bytes and digests remain correct.

## 14. Complete minimal example

This example has one linked source, one analysis with one frame, a freeze,
one transposition, one layer and an initial workspace without undo history.
The source checksum is an illustrative placeholder; no audio file is
included, so original playback requires a matching relink. Analysis remains
available without it.

Archive entry `analyses/an1/chunk-0.jsonl`, exactly one line followed by LF:

```json
{"frame_index":0,"sample_index":0,"timestamp_seconds":0.0,"observations":[{"id":"obs1","frequency_hz":440.0,"amplitude":0.5,"phase_radians":null,"track_id":"track1"}]}
```

The UTF-8 bytes including the LF are 168 bytes and have SHA-256
`43a874ce6e0a79b29bfbb51f83eed3f2dc20ad6a314da1d94295e6fbaffa02bd`.

Archive entry `manifest.json`:

```json
{
  "format": "spivac-session",
  "version": {"major": 1, "minor": 0},
  "session": {
    "id": "session1",
    "name": "Frozen tone",
    "created_at": "2026-01-01T00:00:00Z",
    "modified_at": "2026-01-01T00:00:00Z"
  },
  "sources": [
    {
      "id": "source1",
      "name": "Speech",
      "sample_rate_hz": 48000,
      "channels": 1,
      "duration_samples": 48000,
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "location": {"kind": "relative", "uri": "audio/speech.wav"}
    }
  ],
  "analyses": [
    {
      "id": "an1",
      "source_id": "source1",
      "backend": {"id": "example", "version": "1"},
      "parameters": {"window": "hann", "fft_size": 2048, "hop_size": 512, "tracking": "hungarian"},
      "amplitude_convention": "relative",
      "timing": {"sample_rate_hz": 48000, "frame_reference": "start", "source_offset_seconds": 0.0},
      "frame_count": 1,
      "track_ids": ["track1"],
      "chunks": [
        {
          "path": "analyses/an1/chunk-0.jsonl",
          "first_frame": 0,
          "frame_count": 1,
          "byte_length": 168,
          "sha256": "43a874ce6e0a79b29bfbb51f83eed3f2dc20ad6a314da1d94295e6fbaffa02bd"
        }
      ]
    }
  ],
  "nodes": [
    {
      "id": "node_source",
      "kind": "source",
      "kind_version": 1,
      "inputs": [],
      "enabled": true,
      "output_kind": "temporal",
      "params": {"analysis_id": "an1"}
    },
    {
      "id": "node_freeze",
      "kind": "freeze",
      "kind_version": 1,
      "inputs": ["node_source"],
      "enabled": true,
      "output_kind": "static",
      "params": {
        "requested_seconds": 0.0,
        "resolved_frame_index": 0,
        "resolved_seconds": 0.0,
        "resolution": "nearest_earlier_on_tie"
      }
    },
    {
      "id": "node_transpose",
      "kind": "transpose",
      "kind_version": 1,
      "inputs": ["node_freeze"],
      "enabled": true,
      "output_kind": "static",
      "params": {"unit": "semitones", "amount": 7.0, "selection_id": "sel1"}
    }
  ],
  "selections": [
    {
      "id": "sel1",
      "name": "Tone",
      "anchor_node_id": "node_freeze",
      "domain": "observations",
      "mode": "captured",
      "definition": {
        "members": [{"kind": "observation", "analysis_id": "an1", "observation_id": "obs1"}]
      }
    }
  ],
  "layer_revisions": [
    {
      "id": "layer_rev1",
      "layer_id": "layer1",
      "name": "Frozen tone",
      "output_node_id": "node_transpose",
      "baseline_node_id": "node_freeze",
      "visible": true,
      "muted": false,
      "solo": false
    }
  ],
  "project_revisions": [
    {
      "id": "project1",
      "source_ids": ["source1"],
      "analysis_ids": ["an1"],
      "layer_revision_ids": ["layer_rev1"],
      "selection_ids": ["sel1"]
    }
  ],
  "workspace_revisions": [
    {
      "id": "workspace1",
      "project_revision_id": "project1",
      "active_branch_id": "branch1",
      "branches": [{"id": "branch1", "name": "Main", "head_project_revision_id": "project1"}],
      "comparison_slots": {
        "A": {"project_revision_id": "project1", "layer_revision_id": "layer_rev1", "output_node_id": "node_transpose"},
        "B": null
      }
    }
  ],
  "commands": [],
  "history": {"current_workspace": "workspace1", "undo": [], "redo": []},
  "playback": {
    "mode": "frozen",
    "source_id": null,
    "layer_id": "layer1",
    "cursor_seconds": 0.0,
    "loop": null,
    "speed": 1.0,
    "comparison_side": "A"
  }
}
```

To represent the `P6`/`P7` branching workflow in the editing model, save
both project revisions, both graph paths, the branch-head map and workspace
history snapshots; the current main head and the variant head each point to
their respective project revision. The single-revision example above is
deliberately smaller and does not imply that saved sessions discard history.

## 15. Conformance checks

An implementation of this specification should verify at least:

1. Round-trip a multi-layer project with shared analyses, captured and live
   selections, branching, comparison slots and a non-empty redo path.
2. Verify the exact JSONL bytes and digest in section 14; load only the
   requested chunk of a large analysis.
3. Restore frozen/quantized/transposed results without source audio, device
   state, caches or a new analysis job; missing linked audio is explicit.
4. Reject duplicate IDs/ZIP paths, malformed JSON, invalid numbers, missing
   chunks, checksum failures, graph cycles, broken history paths, and
   ambiguous selection mappings.
5. Preserve unknown extensions; refuse destructive save of unsupported core
   versions or semantics. Test migration failure without replacing the
   original archive.
6. Confirm save/reload preserves `A`/`B`, branch heads, layer order, selection
   binding, current workspace, active undo/redo paths, and immutable source
   analysis even after a cache is deleted.
