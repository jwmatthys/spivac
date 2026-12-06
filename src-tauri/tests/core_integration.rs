use spivac::domain::*;
use spivac::evaluation::{EvaluationCache, Evaluator};
use spivac::session::{save, LoadedSession};
use spivac::workspace::{commit, redo, transact, undo};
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

#[test]
fn branch_checkout_undo_redo_and_reload_reuse_shared_results() {
    let (directory, mut session) = fixture();
    let original = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let mut alpha_node = session.nodes[2].clone();
    alpha_node.id = NodeId::new("alpha_node").unwrap();
    if let Transformation::Transpose { amount, .. } = &mut alpha_node.operation {
        *amount = 12.0;
    }
    let mut beta_node = alpha_node.clone();
    beta_node.id = NodeId::new("beta_node").unwrap();
    if let Transformation::Transpose { amount, .. } = &mut beta_node.operation {
        *amount = -12.0;
    }
    let mut alpha_layer = session.layer_revisions[0].clone();
    alpha_layer.id = LayerRevisionId::new("alpha_layer").unwrap();
    alpha_layer.output_node_id = alpha_node.id.clone();
    let mut beta_layer = alpha_layer.clone();
    beta_layer.id = LayerRevisionId::new("beta_layer").unwrap();
    beta_layer.output_node_id = beta_node.id.clone();
    let mut alpha_project = session.project_revisions[0].clone();
    alpha_project.id = ProjectRevisionId::new("alpha_project").unwrap();
    alpha_project.layer_revision_ids = vec![alpha_layer.id.clone()];
    let mut beta_project = alpha_project.clone();
    beta_project.id = ProjectRevisionId::new("beta_project").unwrap();
    beta_project.layer_revision_ids = vec![beta_layer.id.clone()];
    let mut alpha = session.workspace_revisions[0].clone();
    alpha.id = WorkspaceRevisionId::new("alpha_workspace").unwrap();
    alpha.project_revision_id = alpha_project.id.clone();
    alpha.active_branch_id = Some(BranchId::new("alpha").unwrap());
    alpha.branches.push(Branch {
        id: BranchId::new("alpha").unwrap(),
        name: "Alpha".into(),
        head_project_revision_id: alpha_project.id.clone(),
        extensions: Extensions::new(),
    });
    alpha.branches.push(Branch {
        id: BranchId::new("beta").unwrap(),
        name: "Beta".into(),
        head_project_revision_id: beta_project.id.clone(),
        extensions: Extensions::new(),
    });
    alpha.comparison_slots.b = Some(ComparisonSlot {
        project_revision_id: beta_project.id.clone(),
        layer_revision_id: beta_layer.id.clone(),
        output_node_id: beta_node.id.clone(),
        extensions: Extensions::new(),
    });
    let command = |id: &str, before: WorkspaceRevisionId, after: WorkspaceRevisionId| Command {
        id: CommandId::new(id).unwrap(),
        kind: "branch".into(),
        kind_version: 1,
        description: "Change branch".into(),
        created_at: chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z").unwrap(),
        before_workspace_id: before,
        after_workspace_id: after,
        extensions: Extensions::new(),
    };
    let first_command = command(
        "branch_edit",
        session.history.current_workspace.clone(),
        alpha.id.clone(),
    );
    transact(&mut session, |candidate| {
        candidate
            .nodes
            .extend([alpha_node.clone(), beta_node.clone()]);
        candidate.layer_revisions.extend([alpha_layer, beta_layer]);
        candidate
            .project_revisions
            .extend([alpha_project, beta_project.clone()]);
        Ok((alpha.clone(), first_command))
    })
    .unwrap();

    let cache = EvaluationCache::default();
    let id = AnalysisId::new("an1").unwrap();
    let stores = || BTreeMap::from([(id.clone(), original.analysis_store(&id).unwrap())]);
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let alpha_view = evaluator.evaluate(&alpha_node.id).unwrap();
    let frozen = evaluator
        .evaluate(&NodeId::new("node_freeze").unwrap())
        .unwrap();
    drop(evaluator);

    let mut beta = alpha.clone();
    beta.id = WorkspaceRevisionId::new("beta_workspace").unwrap();
    beta.project_revision_id = beta_project.id;
    beta.active_branch_id = Some(BranchId::new("beta").unwrap());
    let switch = command("switch_beta", alpha.id.clone(), beta.id.clone());
    commit(&mut session, beta.clone(), switch).unwrap();
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let beta_view = evaluator.evaluate(&beta_node.id).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &frozen,
        &evaluator
            .evaluate(&NodeId::new("node_freeze").unwrap())
            .unwrap()
    ));
    assert!(
        (alpha_view.frames[0].observations[0]
            .observation
            .frequency_hz
            - 880.0)
            .abs()
            < 1e-10
    );
    assert!((beta_view.frames[0].observations[0].observation.frequency_hz - 220.0).abs() < 1e-10);
    drop(evaluator);
    undo(&mut session).unwrap();
    assert_eq!(session.history.current_workspace, alpha.id);
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &alpha_view,
        &evaluator.evaluate(&alpha_node.id).unwrap()
    ));
    drop(evaluator);
    redo(&mut session).unwrap();
    assert_eq!(session.history.current_workspace, beta.id);
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &beta_view,
        &evaluator.evaluate(&beta_node.id).unwrap()
    ));
    drop(evaluator);
    undo(&mut session).unwrap();
    let path = directory.path().join("branches.spivac");
    save(&path, &session, &original.assets()).unwrap();
    let mut loaded = LoadedSession::open(path).unwrap();
    assert_eq!(loaded.session.history.redo.len(), 1);
    assert_eq!(
        loaded
            .session
            .workspace_revisions
            .iter()
            .find(|w| w.id == alpha.id)
            .unwrap()
            .comparison_slots
            .b,
        alpha.comparison_slots.b
    );
    redo(&mut loaded.session).unwrap();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let mut restored = Evaluator::with_cache(&loaded.session, stores, cache).unwrap();
    assert_eq!(*restored.evaluate(&alpha_node.id).unwrap(), *alpha_view);
    assert_eq!(*restored.evaluate(&beta_node.id).unwrap(), *beta_view);
}

#[test]
fn numerical_golden_values_and_recomputation_follow_policy() {
    let (directory, mut session) = fixture();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let cases = [
        (
            "six_semitones",
            TransposeUnit::Semitones,
            6.0,
            622.253_967_444_161_8,
        ),
        (
            "seven_semitones",
            TransposeUnit::Semitones,
            7.0,
            659.255_113_825_739_8,
        ),
        (
            "one_semitone_cents",
            TransposeUnit::Cents,
            100.0,
            466.163_761_518_089_9,
        ),
        ("ratio", TransposeUnit::Ratio, 2.0, 880.0),
        ("offset", TransposeUnit::Hertz, 12.5, 452.5),
    ];
    for (name, unit, amount, _) in cases {
        session.nodes.push(TransformationNode {
            id: NodeId::new(name).unwrap(),
            kind_version: 1,
            inputs: vec![NodeId::new("node_freeze").unwrap()],
            enabled: true,
            output_kind: MaterialKind::Static,
            operation: Transformation::Transpose {
                unit,
                amount,
                selection_id: None,
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        });
    }
    let id = AnalysisId::new("an1").unwrap();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let mut evaluator = Evaluator::new(&session, stores).unwrap();
    for (name, _, _, expected) in cases {
        let target = NodeId::new(name).unwrap();
        let original = evaluator.evaluate(&target).unwrap();
        let observation = &original.frames[0].observations[0];
        let actual = observation.observation.frequency_hz;
        assert!(
            actual.is_finite()
                && (actual - expected).abs() <= 1e-12_f64.max(expected.abs() * 1e-10),
            "{name}: {actual} vs {expected}"
        );
        assert_eq!(observation.observation.id.as_str(), "obs1");
        evaluator.clear_cache().unwrap();
        let recomputed = evaluator.evaluate(&target).unwrap();
        assert_eq!(*original, *recomputed, "{name}");
    }
}
