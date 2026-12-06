use spivac::domain::*;
use spivac::evaluation::Evaluator;
use spivac::session::{save, LoadedSession};
use spivac::workspace::{commit, redo, undo};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

fn fixture_from_document(document: &str) -> (tempfile::TempDir, Session) {
    let (chunk, manifest) = session_example::documented_examples(document);
    let session: Session = serde_json::from_str(&manifest).expect("documented session");
    let assets = BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk.into_bytes())]);
    let directory = tempfile::tempdir().expect("directory");
    save(directory.path().join("input.spivac"), &session, &assets).expect("save");
    (directory, session)
}

fn fixture() -> (tempfile::TempDir, Session) {
    fixture_from_document(include_str!("../../docs/SESSION_FILE_FORMAT.md"))
}

#[test]
fn documented_crlf_fixture_preserves_chunk_checksum() {
    let document = include_str!("../../docs/SESSION_FILE_FORMAT.md")
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    let (directory, session) = fixture_from_document(&document);
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).expect("load");
    assert_eq!(loaded.session, session);
    let mut store = loaded
        .analysis_store(&AnalysisId::new("an1").expect("analysis ID"))
        .expect("store");
    store.verify_all().expect("verify documented chunk");
}

fn evaluate_loaded(loaded: &LoadedSession, target: &str) -> f64 {
    let analysis_id = AnalysisId::new("an1").expect("analysis ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&loaded.session, stores).expect("evaluator");
    let view = evaluator
        .evaluate(&NodeId::new(target).expect("node ID"))
        .expect("view");
    view.frames[0].observations[0].observation.frequency_hz
}

#[test]
fn saved_analysis_evaluates_without_source_audio() {
    let (directory, _) = fixture();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).expect("load");
    let expected = 440.0 * 2.0_f64.powf(7.0 / 12.0);
    assert!((evaluate_loaded(&loaded, "node_transpose") - expected).abs() < 1e-10);
    assert_eq!(evaluate_loaded(&loaded, "node_freeze"), 440.0);
}

#[test]
fn saved_redo_and_branch_history_survive_reload() {
    let (directory, mut session) = fixture();
    let original = LoadedSession::open(directory.path().join("input.spivac")).expect("load");
    let mut workspace = session.workspace_revisions[0].clone();
    workspace.id = WorkspaceRevisionId::new("workspace2").expect("workspace ID");
    workspace.branches.push(Branch {
        id: BranchId::new("variant").expect("branch ID"),
        name: "Variant".into(),
        head_project_revision_id: workspace.project_revision_id.clone(),
        extensions: Extensions::new(),
    });
    let command = Command {
        id: CommandId::new("command1").expect("command ID"),
        kind: "create_branch".into(),
        kind_version: 1,
        description: "Create variant".into(),
        created_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z").expect("date"),
        before_workspace_id: session.history.current_workspace.clone(),
        after_workspace_id: workspace.id.clone(),
        extensions: Extensions::new(),
    };
    commit(&mut session, workspace.clone(), command).expect("commit");
    undo(&mut session).expect("undo");
    let path = directory.path().join("undone.spivac");
    save(&path, &session, &original.assets()).expect("save history");
    let mut restored = LoadedSession::open(path).expect("reload").session;
    assert_eq!(restored.history.redo.len(), 1);
    redo(&mut restored).expect("redo after reload");
    assert_eq!(restored.history.current_workspace, workspace.id);
    assert!(restored.workspace_revisions.iter().any(|revision| revision
        .branches
        .iter()
        .any(|branch| branch.id.as_str() == "variant")));
}

#[test]
fn analysis_track_and_observation_are_retrievable_after_reload() {
    let (directory, _) = fixture();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).expect("load");
    let mut store = loaded
        .analysis_store(&AnalysisId::new("an1").expect("analysis ID"))
        .expect("store");
    let observation = store
        .observation(&ObservationId::new("obs1").expect("observation ID"))
        .expect("observation");
    let trajectory = store
        .track(&TrackId::new("track1").expect("track ID"))
        .expect("track");
    assert_eq!(trajectory, vec![(0, observation)]);
    store.clear_cache();
    assert_eq!(store.frame(0).expect("reload frame").timestamp_seconds, 0.0);
}
