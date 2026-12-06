# Session format 1.0 conformance report

This is an implementation audit against [SESSION_FILE_FORMAT.md](SESSION_FILE_FORMAT.md),
not a certification. **Partial** means only the cited paths or examples were
verified; absence of a test is not evidence of conformance.

| Requirement | Status and evidence |
| --- | --- |
| ZIP, UTF-8 JSON, duplicate keys and entry names, safe paths, supported compression and version | Partial: reader validates container metadata and rejects duplicate JSON keys; truncated archive and unknown core-field tests pass. ZIP64, encryption, BOM and unusual encodings need further adversarial fixtures. |
| Required manifest, operation, rule, source-location, frame and observation fields | Partial: `format_conformance` removes documented fields from representative serialized records and all implemented operation/rule/location variants. These are deserialization tests, not exhaustive semantic validation; captured track-member and every nested combination still need tests. |
| Required nullable fields and invalid nulls | Partial: representative documented nulls deserialize; missing nullable fields and a few non-nullable nulls are rejected. This is not an exhaustive null/type cross-product or reference-validity test. |
| Extension preservation | Partial: unknown JSON values survive a save/load on many nested manifest records, frames and observations. Existing tests also exercise live-rule extensions. Every variant, including track members and commands, has not been round-tripped independently. |
| Analysis chunks: order, ranges, byte count and SHA-256 | Partial: multi-chunk round trip, gaps, overlap, order, missing descriptors/assets and bad digest are tested. Two independently valid but mutually inconsistent chunks are rejected by `verify_all()` for duplicate observations and reversed timestamps. Scoped reads do **not** check untouched chunks or cross-chunk invariants; a successful open is not a full integrity scan. |
| Graph, layer, project, branch, history and comparison references | Partial: broken graph/branch/slot references, cycles and history behavior are covered, as are save/load and branch/redo integration; the complete combinatorial matrix and multi-layer shared-analysis scenario remain unverified. |
| Relative and absolute source URIs | **Incomplete**: checks reject empty relative links, leading slash, backslash, NUL and colon, and require `file:///` for absolute links. They do not fully validate URI syntax, UTF-8 percent encoding or resolution behavior. |
| Missing, changed or inaccessible linked source; relink and consent | **Missing**: stored analyses evaluate without audio, but the session API does not expose a source-availability/relink state, source identity verification on access, consent or portability warnings. No relink workflow is implemented. |
| Embedded audio and assets | Partial: required archive entries and stored-asset length/hash are checked when read or saved; adversarial embedded-source cases need broader tests. |
| Resource limits | Partial: manifest and individual uncompressed chunks have 64 MiB limits; archive entries are limited to 100,000; save bounds an asset by its declared length. Oversized chunk and save-asset cases are tested. Exact manifest/entry-count boundaries, compressed-bomb and aggregate-memory behavior are not stress-tested. These implementation limits can reject otherwise valid format files. |
| Unsupported semantics and migrations | Partial: unknown core fields/versions are rejected; original destination survives tested save failure. Migration and read-only inspection are not implemented and migration-failure behavior is untested. |
| Disposable caches, no implicit analysis | Partial: tested core evaluation and stored-analysis reload do not invoke an analysis engine. Cache integrity and scope limitations are detailed in [CACHE_VALIDATION_REPORT.md](CACHE_VALIDATION_REPORT.md). |
| Multi-platform round trip | **Unverified**: tests in this report were run only on Linux x86_64. |

The format's section 15 end-to-end checklist is therefore **not fully met**.
Priorities are source/relink reporting and URI validation, full integrity
handling at appropriate boundaries, expanded adversarial container and
extension cases, and multi-platform verification. A lazy open intentionally
does not validate the contents of every chunk; callers needing complete
integrity must explicitly run `AnalysisStore::verify_all()`.
