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
| Relative and absolute source URIs | Partially Implemented: the safe subset and restrictions below are validated and exercised on Linux. It does not accept every format-valid URI and native Windows/macOS resolution of the new code is unverified. |
| Missing, changed or inaccessible linked source; relink and consent | Partially Implemented: explicit authorized inspection reports status and hashes bytes; verified relink changes only the location. The caller must implement disclosure/authorization and portability warnings. The API does not retain an open verified file for subsequent use; recheck on every access. |
| Embedded audio and assets | Partially Implemented: required archive entries and stored-asset length/hash are checked when read or saved; adversarial embedded-source cases need broader tests. |
| Resource limits | Partially Implemented: manifest and individual uncompressed chunks have 64 MiB limits; archive entries are limited to 100,000; save bounds an asset by its declared length. Oversized chunk and save-asset cases are tested. Exact manifest/entry-count boundaries, compressed-bomb and aggregate-memory behavior are not stress-tested. These implementation limits can reject otherwise valid format files. |
| Unsupported semantics and migrations | Partially Implemented: unknown core fields/versions are rejected; original destination survives tested save failure. Migration and read-only inspection are not implemented and migration-failure behavior is untested. |
| Disposable caches, no implicit analysis | Partially Implemented: tested core evaluation and stored-analysis reload do not invoke an analysis engine. Archive-content fingerprints reject the reproduced stale-hit scenario; concurrency and full format conformance remain unverified. See [CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md). |
| Native cross-platform source handling | Not Implemented as verified behavior: the new source code has only been run on Linux, not Windows or macOS. |

## Linked source URI and relink policy

The core accepts ASCII URI path characters and UTF-8 bytes encoded as `%HH`.
Relative links are resolved against the session file's directory. Literal or
percent-encoded `..` components are allowed, as explicitly confirmed for the
accepted format; the caller must disclose and authorize the resolved path,
including symlink targets. Absolute links use `file:///` with an empty
authority: POSIX paths resolve on Unix, and `/C:/...` drive paths on Windows.
Absolute links are not portable. The implementation rejects remote authorities,
other schemes, query/fragment syntax, invalid escapes or UTF-8, raw non-ASCII,
controls/NUL, backslashes, encoded separators, relative colons and dot
segments in absolute paths. Colon restrictions and encoded-separator rejection
are a conservative subset rather than all legal URI references; this remains
a format-compatibility gap. UNC and non-native absolute paths are unsupported.

`linked_source_path` and `linked_location_path` resolve without opening the
source. After the caller grants access, `inspect_linked_source_authorized`
returns available, missing, changed (including the observed SHA-256), or
inaccessible. `relink_source_authorized` accepts a candidate location only
when its bytes match the source's recorded SHA-256, leaving analysis and
source identity unchanged; existing unknown location extensions are retained
and conflicting replacements are rejected. Relink does not create an undo
command. Save persists the new location. Hashing verifies the file at the time of inspection, not
its identity at a later access; symlink or file replacement races require a
future consumer to open and verify the actual file it uses. The core itself
does not provide a consent UI or enforce authorization of callers.

The format's section 15 end-to-end checklist is therefore **not fully met**.
Priorities are complete URI compatibility, safe source access and consent
integration, expanded adversarial container and extension cases, and native
platform verification. A lazy open intentionally
does not validate the contents of every chunk; callers needing complete
integrity must explicitly run `AnalysisStore::verify_all()`.
