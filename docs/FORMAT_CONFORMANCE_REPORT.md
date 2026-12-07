# Session format 1.0 conformance report

This is an implementation audit against [SESSION_FILE_FORMAT.md](SESSION_FILE_FORMAT.md),
not a certification. **Partially Implemented** means only the cited paths or examples were
verified; absence of a test is not evidence of conformance. The categories
below are **Implemented**, **Partially Implemented**, and **Not Implemented**.

| Requirement | Status and evidence |
| --- | --- |
| ZIP, UTF-8 JSON, duplicate keys and entry names, safe paths, supported compression and version | Partially Implemented: reader validates container metadata and rejects duplicate JSON keys; truncated archive and unknown core-field tests pass. ZIP64, encryption, BOM and unusual encodings need further adversarial fixtures. |
| Required manifest, operation, rule, source-location, frame and observation fields | Partially Implemented: `format_conformance` removes documented fields from representative serialized records, operation/rule/location variants and both captured member kinds. These are deserialization tests, not exhaustive semantic validation. |
| Required nullable fields and invalid nulls | Partially Implemented: representative documented nulls deserialize; missing nullable fields and a few non-nullable nulls are rejected. This is not an exhaustive null/type cross-product or reference-validity test. |
| Extension preservation | Partially Implemented: unknown values survive archive round-trip at many nested locations; all operation parameters, live rules, source-location variants and captured track members additionally have serde-only round trips. Commands and all combinations have not been independently archive-round-tripped. |
| Analysis chunks: order, ranges, byte count and SHA-256 | Partially Implemented: multi-chunk round trip, gaps, overlap, order, missing descriptors/assets and bad digest are tested. Two individually valid but mutually inconsistent chunks are rejected by `verify_all()` for duplicate observations and reversed timestamps. Scoped reads do **not** check untouched chunks or cross-chunk invariants; a successful open is not a full integrity scan. |
| Graph, layer, project, branch, history and comparison references | Partially Implemented: broken graph/branch/slot references, cycles and history behavior are covered, as are save/load and branch/redo integration; the complete combinatorial matrix and multi-layer shared-analysis scenario remain unverified. |
| Relative and absolute source URIs | Partially Implemented: documented URI-reference subset and native resolution behavior below are verified on Linux, Windows and current-revision macOS. Some legal URI syntax is intentionally rejected as ambiguous. |
| Missing, changed or inaccessible linked source; relink and consent | Partially Implemented: status, digest verification, relink and save/reload behavior are tested on Linux, Windows and current-revision macOS. APIs cannot enforce consent; the caller must authorize before inspection/relink. Inspection returns a path/status, not a held open handle, so replacement after verification remains possible. |
| Embedded audio and assets | Partially Implemented: required archive entries and stored-asset length/hash are checked when read or saved; adversarial embedded-source cases need broader tests. |
| Resource limits | Partially Implemented: manifest and individual uncompressed chunks have 64 MiB limits; archive entries are limited to 100,000; save bounds an asset by its declared length; the compressed archive snapshot is limited to 512 MiB. Unit and sparse-file tests cover the snapshot boundary and rejection. Aggregate process-memory limits, compression-ratio limits and broader hostile-archive stress tests remain unverified. These implementation limits can reject otherwise valid format files. |
| Unsupported semantics and migrations | Partially Implemented: unknown core fields/versions are rejected; original destination survives tested save failure. Migration and read-only inspection are not implemented and migration-failure behavior is untested. |
| Disposable caches, no implicit analysis | Partially Implemented: tested core evaluation and stored-analysis reload do not invoke an analysis engine. Cache fingerprints identify immutable in-memory snapshots; disk changes are observed only after reload. Concurrent capture and full format conformance remain unverified. See [CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md). |
| Native cross-platform source handling | Partially Implemented: the expanded suite is verified on Linux, native Windows and native macOS for this revision. The remaining limitations below are format and implementation coverage gaps, not a current macOS platform-test gap. |

## Linked source URI and relink policy

### URI form matrix

| URI form | Result | Platform behavior / format assessment |
| --- | --- | --- |
| Relative path such as `audio/speech.wav` | Supported | Resolved against the session directory. |
| Relative path containing UTF-8 percent encoding, spaces or escaped punctuation | Supported when decoding produces a valid path | Invalid UTF-8, NUL, controls, malformed escapes and raw non-ASCII are rejected. This matches the format's UTF-8 percent-encoding requirement. |
| Relative literal or percent-encoded `..` path, including outside session directory | Supported | Dot segments normalize lexically. Explicitly allowed by section 4; caller authorization/disclosure still applies. |
| Raw colon in first relative segment (e.g. `a:b`) | Rejected | Scheme ambiguity; `%3A` passes URI validation, but native Windows resolution rejects decoded colons in relative paths. |
| Percent-encoded `/` or `\` (`%2F`, `%2f`, `%5C`, `%5c`) | Rejected | Session Format 1.0 now explicitly prohibits encoded path separators because they can change component boundaries after decoding. |
| Absolute `file:///...` URI | Supported when locally representable | Native Windows tests verify drive-absolute `/C:/...` resolution and relinking; POSIX paths on Windows return `UnsupportedPlatform`. Unix resolves POSIX paths. |
| Absolute `file:///` root URI | Supported | Resolves to the filesystem root on Unix; Windows rejects it because no drive is specified. |
| Absolute `file://localhost/...` URI | Supported as a local-file extension | Resolves like `file:///...`; the specification example uses an empty authority, while localhost is accepted too. |
| Absolute file URI with dot segments or escaped UTF-8/spaces | Supported | Dot segments normalize lexically; percent-decoded path bytes must be UTF-8. |
| Network authority / UNC (`file://host/...`, `file:////host/...`) | Rejected | Network URLs are not permitted by 1.0. |
| Other schemes, raw query/fragment delimiters, empty relative URI | Rejected | No audio-source interpretation is specified for these forms. |
| Malformed `%HH`, invalid UTF-8, controls/NUL | Rejected | Avoids malformed or invalid filesystem paths. |

This table states implementation behavior, not a claim that every URI form
accepted by a general URI-reference parser is implemented. Remote sources are
explicitly outside the format. Native Windows and current-revision macOS
behavior are verified below.

### Source-access contract

`linked_location_path` and `linked_source_path` resolve and return a path; they
do not open it. The caller must disclose the resolved target, including any
symlink target, and obtain authorization **before** calling
`inspect_linked_source_authorized` or `relink_source_authorized`. The API
names do not enforce or prove consent.

Inspection opens a regular file, hashes bytes read from that open handle, and
reports `Available` only when the digest equals the recorded source SHA-256.
It distinguishes `Missing`, `Changed` (including observed digest) and
`Inaccessible`. Relinking changes only the stored location after candidate
bytes match the recorded digest; a rejected candidate leaves the old location
unchanged. Existing location extensions are retained and conflicting values
are errors. Tests cover save/reload persistence. Relinking does not change
source identity, analysis content, or create an undo command.

Verification applies only to bytes read during inspection/relink. The API
returns a path/status, not a verified open file handle, so later replacement,
symlink retargeting or modification is not prevented. A consumer that reads
the source must re-open and verify the actual handle it consumes, after
authorization. Absolute links are not portable; the caller should warn when
saving them.

## Platform evidence and remaining gaps

- **Verified locally on Linux:** current source-link tests cover relative and
  parent-directory links, absolute file URIs, URI validation, status states,
  digest-checked relink, save/reload, and snapshot use after disk mutation.
- **Verified locally on native Windows (2026-12-07):** all 12
  `source_links` tests pass, including Windows-only path-rejection tests.
  `file:///C:/...` resolves as a drive-absolute path; `file://localhost/C:/...`
  resolves to the same local target. Native absolute URI relinking survives
  save/reload, and absolute dot segments normalize. Relative colon segments
  (including decoded `%3A`) and non-native/ambiguous absolute forms such as
  `file:///tmp/audio.wav`, `file:///C:`, and `file:///C:relative.wav` return
  `UnsupportedPlatform`. Drive-colon syntax in `file:///C:/...` is accepted.
  `%2F`, `%2f`, `%5C`, and `%5c` are rejected in relative, traversal, and
  absolute URI paths. Encoded `..` is not rejected: it is decoded and
  normalized as a dot segment, matching the format's explicit allowance for
  parent-directory links; it may resolve outside the session directory.
- **Verified locally on native Apple Silicon macOS (2026-12-07):** all 11
  `source_links` tests pass. Normal and parent-directory relative paths,
  literal and encoded `..` normalization, `file:///...` and
  `file://localhost/...` resolution, all four encoded separator spellings
  (`%2F`, `%2f`, `%5C`, `%5c`), source status reporting, digest-checked
  relinking and save/reload persistence passed. The platform-specific
  POSIX-colon filename test ran; Windows-only rejection tests do not compile
  on macOS.
- **Remaining verification scope:** native macOS source-link behavior for the
  tested cases is verified. Historical CI and numerical-golden results cover
  earlier commits only; they are not current-revision macOS evidence.
- **Implementation limitation:** non-native absolute paths and selected
  URI forms are rejected, with platform behavior stated above. Encoded path
  separators are invalid by the explicit specification decision. The core
  cannot enforce user consent or guarantee a file remains unchanged after
  verification; future source consumers must enforce the contract.
- **Accepted resource policy:** the 512 MiB compressed archive snapshot cap
  is below unlimited format size; 1.0 permits readers to reject excessive
  sizes if they report why. See [CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md).
- **Specification clarified:** encoded slash and backslash are invalid in all
  URI paths, case-insensitively. The URI form matrix records platform-specific
  resolution and remaining implementation restrictions.

The format's section 15 end-to-end checklist is **not fully verified**. Open
captures the archive but intentionally does not validate every chunk;
callers needing complete integrity must explicitly run
`AnalysisStore::verify_all()`.
