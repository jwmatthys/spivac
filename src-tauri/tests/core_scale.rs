use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::{EvaluationCache, Evaluator};
use spivac::session::{save, LoadedSession};
use spivac::workspace::{redo, undo};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

#[path = "support/session_example.rs"]
mod session_example;

fn fixture(frame_count: u64) -> (Session, BTreeMap<String, Vec<u8>>) {
    let (_, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = serde_json::from_str(&manifest).unwrap();
    let midpoint = frame_count / 2;
    session.sources[0].duration_samples = frame_count * 512;
    session.analyses[0].frame_count = frame_count;
    session.analyses[0].chunks.clear();
    session.analyses[0].track_ids = (0..8)
        .map(|index| TrackId::new(format!("track{index}")).unwrap())
        .collect();
    if let Transformation::Freeze {
        requested_seconds,
        resolved_frame_index,
        resolved_seconds,
        ..
    } = &mut session.nodes[1].operation
    {
        *resolved_frame_index = midpoint;
        *resolved_seconds = midpoint as f64 * 512.0 / 48_000.0;
        *requested_seconds = *resolved_seconds;
    }
    if let SelectionDefinition::Captured { members, .. } = &mut session.selections[0].definition {
        members[0] = ElementRef::Observation {
            analysis_id: session.analyses[0].id.clone(),
            observation_id: ObservationId::new(format!("obs{midpoint}_0")).unwrap(),
            extensions: Extensions::new(),
        };
    }
    let mut assets = BTreeMap::new();
    for (chunk_number, first) in (0..frame_count).step_by(256).enumerate() {
        let end = (first + 256).min(frame_count);
        let mut bytes = Vec::new();
        for index in first..end {
            let frame = AnalysisFrame {
                frame_index: index,
                sample_index: index * 512,
                timestamp_seconds: index as f64 * 512.0 / 48_000.0,
                observations: (0..8)
                    .map(|partial| Observation {
                        id: ObservationId::new(format!("obs{index}_{partial}")).unwrap(),
                        frequency_hz: 200.0 + f64::from(partial) * 20.0,
                        amplitude: 0.1 + f64::from(partial) / 50.0,
                        phase_radians: None,
                        track_id: Some(TrackId::new(format!("track{partial}")).unwrap()),
                        extensions: Extensions::new(),
                    })
                    .collect(),
                extensions: Extensions::new(),
            };
            serde_json::to_writer(&mut bytes, &frame).unwrap();
            bytes.push(b'\n');
        }
        let path = format!("analyses/an1/chunk-{chunk_number}.jsonl");
        session.analyses[0].chunks.push(ChunkDescriptor {
            path: path.clone(),
            first_frame: first,
            frame_count: end - first,
            byte_length: bytes.len() as u64,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            extensions: Extensions::new(),
        });
        assets.insert(path, bytes);
    }

    let mut input = NodeId::new("node_freeze").unwrap();
    for index in 0..32 {
        let id = NodeId::new(format!("gain{index}")).unwrap();
        session.nodes.push(TransformationNode {
            id: id.clone(),
            kind_version: 1,
            inputs: vec![input],
            enabled: true,
            output_kind: MaterialKind::Static,
            operation: Transformation::Gain {
                multiplier: 1.001,
                selection_id: None,
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        });
        input = id;
    }
    session.nodes.push(TransformationNode {
        id: NodeId::new("alternative").unwrap(),
        kind_version: 1,
        inputs: vec![input],
        enabled: true,
        output_kind: MaterialKind::Static,
        operation: Transformation::Transpose {
            unit: TransposeUnit::Semitones,
            amount: 12.0,
            selection_id: None,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });

    let initial = session.workspace_revisions[0].clone();
    let mut previous = initial.id.clone();
    for index in 0..128 {
        let mut workspace = initial.clone();
        workspace.id = WorkspaceRevisionId::new(format!("history{index}")).unwrap();
        workspace.branches.push(Branch {
            id: BranchId::new("variant").unwrap(),
            name: "Variant".into(),
            head_project_revision_id: workspace.project_revision_id.clone(),
            extensions: Extensions::new(),
        });
        if index % 2 == 1 {
            workspace.active_branch_id = Some(BranchId::new("variant").unwrap());
        }
        let command = Command {
            id: CommandId::new(format!("edit{index}")).unwrap(),
            kind: "checkout".into(),
            kind_version: 1,
            description: "Synthetic history".into(),
            created_at: session.session.created_at,
            before_workspace_id: previous,
            after_workspace_id: workspace.id.clone(),
            extensions: Extensions::new(),
        };
        previous = workspace.id.clone();
        session.history.undo.push(command.id.clone());
        session.commands.push(command);
        session.workspace_revisions.push(workspace);
    }
    session.history.current_workspace = previous;
    (session, assets)
}

fn run_scale(frame_count: u64) {
    let started = Instant::now();
    let (session, assets) = fixture(frame_count);
    let fixture_time = started.elapsed();
    let bytes: u64 = session.analyses[0]
        .chunks
        .iter()
        .map(|c| c.byte_length)
        .sum();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.spivac");
    let started = Instant::now();
    save(&path, &session, &assets).unwrap();
    let save_time = started.elapsed();
    drop(assets);
    let archive_bytes = std::fs::metadata(&path).unwrap().len();
    let started = Instant::now();
    let mut loaded = LoadedSession::open(&path).unwrap();
    let open_time = started.elapsed();
    assert_eq!(loaded.session, session);
    let id = session.analyses[0].id.clone();
    let budget = 80_000 + session.analyses[0].chunks.len() * 1_200;
    let cache = EvaluationCache::new(budget);
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let started = Instant::now();
    let mut evaluator = Evaluator::with_cache(&loaded.session, stores, cache.clone()).unwrap();
    let evaluator_time = started.elapsed();
    let midpoint = frame_count / 2;
    let started = Instant::now();
    let scope = evaluator
        .evaluate_frames(&NodeId::new("node_source").unwrap(), midpoint, midpoint + 1)
        .unwrap();
    let scoped_time = started.elapsed();
    assert_eq!(scope.frames.len(), 1);
    assert_eq!(scope.frames[0].observations.len(), 8);
    let started = Instant::now();
    let frozen = evaluator
        .evaluate(&NodeId::new("node_freeze").unwrap())
        .unwrap();
    let freeze_time = started.elapsed();
    assert_eq!(frozen.frames[0].frame_index, midpoint);
    let target = NodeId::new("gain31").unwrap();
    let alternative = NodeId::new("alternative").unwrap();
    let started = Instant::now();
    let base = evaluator.evaluate(&target).unwrap();
    let branch = evaluator.evaluate(&alternative).unwrap();
    let cold_graph_time = started.elapsed();
    assert!(
        (base.frames[0].observations[0].observation.amplitude - 0.1 * 1.001_f64.powi(32)).abs()
            < 1e-12
    );
    assert_eq!(
        branch.frames[0].observations[0].observation.frequency_hz,
        400.0
    );
    let started = Instant::now();
    for _ in 0..20 {
        assert_eq!(*evaluator.evaluate(&target).unwrap(), *base);
        assert_eq!(*evaluator.evaluate(&alternative).unwrap(), *branch);
    }
    let repeat_time = started.elapsed();
    let stats = cache.stats().unwrap();
    assert!(stats.hits > 0);
    assert!(stats.evictions > 0, "{stats:?}");
    assert!(stats.estimated_bytes <= budget);
    assert!(!Arc::ptr_eq(&base, &branch));
    drop(evaluator);
    let started = Instant::now();
    for _ in 0..10 {
        undo(&mut loaded.session).unwrap();
    }
    for _ in 0..10 {
        redo(&mut loaded.session).unwrap();
    }
    let history_time = started.elapsed();
    assert_eq!(
        loaded.session.history.current_workspace,
        session.history.current_workspace
    );
    let roundtrip = directory.path().join("roundtrip.spivac");
    let started = Instant::now();
    save(&roundtrip, &loaded.session, &loaded.assets()).unwrap();
    let resave_time = started.elapsed();
    let reloaded = LoadedSession::open(roundtrip).unwrap();
    assert_eq!(reloaded.session, session);
    let stores = BTreeMap::from([(id.clone(), reloaded.analysis_store(&id).unwrap())]);
    let mut restored = Evaluator::new(&reloaded.session, stores).unwrap();
    assert_eq!(*restored.evaluate(&target).unwrap(), *base);
    assert_eq!(*restored.evaluate(&alternative).unwrap(), *branch);
    println!("frames={frame_count} observations={} chunks={} history=128 graph_nodes=32 json_bytes={bytes} zip_bytes={archive_bytes} fixture={fixture_time:?} save={save_time:?} open={open_time:?} evaluator={evaluator_time:?} scope={scoped_time:?} freeze={freeze_time:?} cold_graph={cold_graph_time:?} repeated_40={repeat_time:?} undo_redo_20={history_time:?} resave={resave_time:?} cache={stats:?}", frame_count * 8, session.analyses[0].chunks.len());
}

#[test]
#[ignore = "large-session measurement"]
fn large_session_10k() {
    run_scale(10_000);
}

#[test]
#[ignore = "large-session measurement"]
fn large_session_100k() {
    run_scale(100_000);
}
