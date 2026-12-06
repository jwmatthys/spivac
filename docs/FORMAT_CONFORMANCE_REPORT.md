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
| Relative and absolute source URIs | Partially Implemented: the subset and restrictions below are validated and exercised on Linux. It does not accept every format-valid URI and native Windows/macOS resolution of the latest changes is unverified. |
| Missing, changed or inaccessible linked source; relink and consent | Partially Implemented: explicit authorized inspection reports status and hashes bytes; verified relink changes only the location. The caller must implement disclosure/authorization and portability warnings. The API does not retain an open verified file for subsequent use; recheck on every access. |
| Embedded audio and assets | Partially Implemented: required archive entries and stored-asset length/hash are checked when read or saved; adversarial embedded-source cases need broader tests. |
| Resource limits | Partially Implemented: manifest and individual uncompressed chunks have 64 MiB limits; archive entries are limited to 100,000; save bounds an asset by its declared length. Session open now retains the entire compressed archive in memory without a snapshot-size limit. Oversized chunk and save-asset cases are tested; archive-sized or aggregate-memory exhaustion, exact boundaries and compressed bombs remain risks. These implementation limits can reject otherwise valid format files. |
| Unsupported semantics and migrations | Partially Implemented: unknown core fields/versions are rejected; original destination survives tested save failure. Migration and read-only inspection are not implemented and migration-failure behavior is untested. |
| Disposable caches, no implicit analysis | Partially Implemented: tested core evaluation and stored-analysis reload do not invoke an analysis engine. Cache fingerprints identify immutable in-memory snapshots; disk changes are observed only after reload. Concurrent capture and full format conformance remain unverified. See [CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md). |
| Native cross-platform source handling | Partially Implemented: baseline relative-link status and relink tests passed on Linux, Windows and macOS; expanded URI handling and native absolute links have not yet been verified on Windows or macOS. |

## Linked source URI and relink policy

The core accepts ASCII URI path characters and UTF-8 bytes encoded as `%HH`.
Relative links are resolved against the session file's directory. Literal or
percent-encoded `..` components are allowed, as explicitly confirmed for the
accepted format; the caller must disclose and authorize the resolved path,
including symlink targets. Dot segments are decoded and normalized lexically
before filesystem access, so `link/../file` does not follow `link` as a
symlink before resolving `..`. Absolute links use the case-insensitive
`file` scheme with an empty or `localhost` authority: POSIX paths resolve on Unix, and
`/C:/...` drive paths on Windows. Unix treats `/C:/...` as a POSIX path,
not as a Windows drive; absolute links are not portable.

The parser rejects remote authorities, other schemes, query/fragment syntax,
invalid escapes or UTF-8, raw non-ASCII, controls/NUL, raw backslashes and
encoded `/`. A raw colon is not allowed in the first relative segment, but
encoded colons there and colons in later segments are accepted. Encoded
backslashes are accepted as POSIX filename characters. Windows rejects
decoded colons or backslashes in relative paths and, apart from the drive
colon, in absolute paths, returning `UnsupportedPlatform`. UNC paths and empty
relative references are not supported. These restrictions are a conservative subset, not full
Session Format 1.0 URI-reference compatibility.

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

## Platform evidence and remaining gaps

- **Verified baseline:** all six source-link tests passed on Linux, Windows
  and macOS in [CI run 47629062496](https://github.com/jwmatthys/spivac/actions/runs/47629062496)
  for commit `1764fae`. They cover relative links, status, relink, persistence
  and extension behavior, but not native absolute links. The core-test steps
  also passed on all three platforms for commit `f981344` in
  [CI run 47629843002](https://github.com/jwmatthys/spivac/actions/runs/47629843002);
  the overall build was still in progress when checked.
- **Verified locally:** the expanded source-link suite passes on Linux,
  including native absolute paths, Unicode, escaped punctuation, dot segments,
  relink and reload. Windows-specific rejection tests are present but not run
  here; the latest changes have not been tested natively on Windows or macOS.
- **Implementation gaps:** format-valid URI forms above remain unsupported.
  Consent, portability warnings and verification of the actual file at later
  use require integration by a future source consumer.
- **Verification gaps:** run the updated suite on native Windows and macOS,
  and expand adversarial format cases listed in the checklist. Baseline CI
  results do not prove the uncommitted changes work on those platforms.
- **Documentation gap:** the specification does not enumerate every
  supported platform-specific URI form or consumer authorization mechanism;
  the implementation restrictions are recorded here rather than presented as
  format requirements.

The format's section 15 end-to-end checklist is therefore **not fully met**.
Priorities are complete URI compatibility, safe source access and consent
integration, expanded adversarial container and extension cases, and native
platform verification. Open captures the whole archive but intentionally
does not validate the contents of every chunk; callers needing complete
integrity must explicitly run `AnalysisStore::verify_all()`.
