use sha2::{Digest, Sha256};
use spivac::domain::{Extensions, Session, SourceId, SourceLocation};
use spivac::evaluation::{EvaluationCache, Evaluator};
use spivac::session::{save, LinkedSourceStatus, LoadedSession, RelinkResult, Validate};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

fn relative(uri: &str) -> SourceLocation {
    SourceLocation::Relative {
        uri: uri.into(),
        extensions: Extensions::new(),
    }
}

fn fixture() -> (tempfile::TempDir, LoadedSession) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = serde_json::from_str(&manifest).unwrap();
    session.sources[0].sha256 = format!("{:x}", Sha256::digest(b"original audio"));
    session.sources[0].location = relative("../audio%20file.wav");
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("project")).unwrap();
    let path = dir.path().join("project/session.spivac");
    let assets = BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk.into_bytes())]);
    save(&path, &session, &assets).unwrap();
    (dir, LoadedSession::open(path).unwrap())
}

#[test]
fn source_status_distinguishes_missing_changed_and_matching() {
    let (dir, loaded) = fixture();
    let id = SourceId::new("source1").unwrap();
    let resolved = loaded.linked_source_path(&id).unwrap();
    assert!(matches!(
        loaded.inspect_linked_source_authorized(&id).unwrap(),
        LinkedSourceStatus::Missing { .. }
    ));
    std::fs::write(dir.path().join("audio file.wav"), b"different").unwrap();
    let changed = loaded.inspect_linked_source_authorized(&id).unwrap();
    assert!(changed.relink_required());
    assert!(matches!(changed, LinkedSourceStatus::Changed { .. }));
    std::fs::write(dir.path().join("audio file.wav"), b"original audio").unwrap();
    let available = loaded.inspect_linked_source_authorized(&id).unwrap();
    assert!(!available.relink_required());
    assert!(matches!(available, LinkedSourceStatus::Available { path } if path == resolved));
}

#[test]
fn relink_only_changes_location_after_matching_digest_and_survives_reload() {
    let (dir, mut loaded) = fixture();
    let id = SourceId::new("source1").unwrap();
    let location = relative("../replacement.wav");
    let original = loaded.session.sources[0].clone();
    assert!(matches!(
        loaded
            .relink_source_authorized(&id, location.clone())
            .unwrap(),
        RelinkResult::Rejected(LinkedSourceStatus::Missing { .. })
    ));
    std::fs::write(dir.path().join("replacement.wav"), b"not original").unwrap();
    assert!(matches!(
        loaded
            .relink_source_authorized(&id, location.clone())
            .unwrap(),
        RelinkResult::Rejected(LinkedSourceStatus::Changed { .. })
    ));
    assert_eq!(loaded.session.sources[0], original);
    std::fs::write(dir.path().join("replacement.wav"), b"original audio").unwrap();
    assert!(matches!(
        loaded
            .relink_source_authorized(&id, location.clone())
            .unwrap(),
        RelinkResult::Relinked { .. }
    ));
    assert_eq!(loaded.session.sources[0].location, location);
    let path = dir.path().join("project/relinked.spivac");
    save(&path, &loaded.session, &loaded.assets()).unwrap();
    let reloaded = LoadedSession::open(path).unwrap();
    assert!(matches!(
        reloaded.inspect_linked_source_authorized(&id).unwrap(),
        LinkedSourceStatus::Available { .. }
    ));
    assert_eq!(reloaded.session.analyses, loaded.session.analyses);
}

#[test]
fn directory_sources_are_inaccessible_and_do_not_relink() {
    let (dir, mut loaded) = fixture();
    let id = SourceId::new("source1").unwrap();
    std::fs::create_dir(dir.path().join("directory")).unwrap();
    let original = loaded.session.sources[0].location.clone();
    let result = loaded
        .relink_source_authorized(&id, relative("../directory"))
        .unwrap();
    assert!(matches!(
        result,
        RelinkResult::Rejected(LinkedSourceStatus::Inaccessible { .. })
    ));
    assert_eq!(loaded.session.sources[0].location, original);
}

#[test]
fn uri_validation_rejects_malformed_and_ambiguous_paths() {
    let (_, loaded) = fixture();
    for uri in [
        "",
        "/tmp/file",
        "//server/file",
        "https://example/a",
        "a:b",
        "a%3Ab",
        "a%2fb",
        "a%5Cb",
        "a%00b",
        "a%0Ab",
        "a%FF",
        "a%",
        "a%0X",
        "a b",
        "a?b",
        "a#b",
        "a\\b",
    ] {
        let mut session = loaded.session.clone();
        session.sources[0].location = relative(uri);
        assert!(session.validate().is_err(), "{uri}");
    }
    for uri in [
        "../audio%20file.wav",
        "sub/%E2%99%AB.wav",
        "%2e%2e/example.wav",
    ] {
        let mut session = loaded.session.clone();
        session.sources[0].location = relative(uri);
        assert!(session.validate().is_ok(), "{uri}");
    }
    for uri in [
        "http:///a",
        "file://host/a",
        "file:////host/a",
        "file:///a%2fb",
        "file:///a%00b",
        "file:///a%FF",
        "file:///C:",
        "file:///a?b",
        "file:///tmp/../secret",
        "file:///tmp/%2e%2e/secret",
    ] {
        let mut session = loaded.session.clone();
        session.sources[0].location = SourceLocation::AbsoluteFile {
            uri: uri.into(),
            extensions: Extensions::new(),
        };
        assert!(session.validate().is_err(), "{uri}");
    }
    for uri in ["file:///tmp/a%20b.wav", "file:///C:/audio/a.wav"] {
        let mut session = loaded.session.clone();
        session.sources[0].location = SourceLocation::AbsoluteFile {
            uri: uri.into(),
            extensions: Extensions::new(),
        };
        assert!(session.validate().is_ok(), "{uri}");
    }
}

#[test]
fn linked_audio_replacement_does_not_change_saved_analysis_or_reanalyze() {
    let (dir, loaded) = fixture();
    let source = SourceId::new("source1").unwrap();
    let analysis = loaded.session.analyses[0].id.clone();
    let node = loaded.session.nodes[1].id.clone();
    let cache = EvaluationCache::default();
    let stores = BTreeMap::from([(analysis.clone(), loaded.analysis_store(&analysis).unwrap())]);
    let mut evaluator = Evaluator::with_cache(&loaded.session, stores, cache.clone()).unwrap();
    std::fs::write(dir.path().join("audio file.wav"), b"original audio").unwrap();
    assert!(matches!(
        loaded.inspect_linked_source_authorized(&source).unwrap(),
        LinkedSourceStatus::Available { .. }
    ));
    let before = evaluator.evaluate(&node).unwrap();
    std::fs::write(dir.path().join("audio file.wav"), b"changed audio!").unwrap();
    assert!(matches!(
        loaded.inspect_linked_source_authorized(&source).unwrap(),
        LinkedSourceStatus::Changed { .. }
    ));
    let after = evaluator.evaluate(&node).unwrap();
    assert_eq!(*before, *after);
    assert!(cache.stats().unwrap().hits > 0);
}

#[test]
fn relink_preserves_unknown_location_extensions_and_rejects_conflicts() {
    let (dir, mut loaded) = fixture();
    let id = SourceId::new("source1").unwrap();
    if let SourceLocation::Relative { extensions, .. } = &mut loaded.session.sources[0].location {
        extensions.insert(
            "org.example.source".into(),
            serde_json::json!({"retained": true}),
        );
    }
    let original = loaded.session.sources[0].location.clone();
    std::fs::write(dir.path().join("replacement.wav"), b"original audio").unwrap();
    let mut conflicting = relative("../replacement.wav");
    if let SourceLocation::Relative { extensions, .. } = &mut conflicting {
        extensions.insert("org.example.source".into(), serde_json::json!(false));
    }
    assert!(matches!(
        loaded.relink_source_authorized(&id, conflicting),
        Err(spivac::session::SourceAccessError::ExtensionConflict(_))
    ));
    assert_eq!(loaded.session.sources[0].location, original);
    assert!(matches!(
        loaded
            .relink_source_authorized(&id, relative("../replacement.wav"))
            .unwrap(),
        RelinkResult::Relinked { .. }
    ));
    let path = dir.path().join("project/relinked.spivac");
    save(&path, &loaded.session, &loaded.assets()).unwrap();
    let reloaded = LoadedSession::open(path).unwrap();
    assert!(matches!(
        &reloaded.session.sources[0].location,
        SourceLocation::Relative { extensions, .. }
            if extensions.get("org.example.source") == Some(&serde_json::json!({"retained":true}))
    ));
}
