use super::*;
use crate::session::{save, LoadedSession};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write;

fn example() -> (tempfile::TempDir, Session) {
    let (session, assets) = crate::session::tests::example();
    let directory = tempfile::tempdir().expect("directory");
    save(directory.path().join("input.spivac"), &session, &assets).expect("save");
    (directory, session)
}

fn evaluate(operation: Transformation) -> Result<Arc<ComputedView>, EvaluationError> {
    let (directory, mut session) = example();
    let id = NodeId::new("extra").expect("node ID");
    session.nodes.push(TransformationNode {
        id: id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_freeze").expect("input")],
        enabled: true,
        output_kind: MaterialKind::Static,
        operation,
        extensions: Extensions::new(),
    });
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).expect("load");
    let analysis_id = AnalysisId::new("an1").expect("analysis ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    Evaluator::new(&session, stores)?.evaluate(&id)
}

fn frequency(view: &ComputedView) -> f64 {
    view.frames[0].observations[0].observation.frequency_hz
}

#[test]
fn transpose_by_fifth_preserves_identity() {
    let result = evaluate(Transformation::Transpose {
        unit: TransposeUnit::Semitones,
        amount: 7.0,
        selection_id: None,
        extensions: Extensions::new(),
    })
    .expect("evaluate");
    assert!((frequency(&result) - 440.0 * 2.0_f64.powf(7.0 / 12.0)).abs() < 1e-10);
    assert_eq!(
        result.frames[0].observations[0].observation.id.as_str(),
        "obs1"
    );
}

#[test]
fn gain_changes_amplitude_not_frequency() {
    let result = evaluate(Transformation::Gain {
        multiplier: 0.4,
        selection_id: None,
        extensions: Extensions::new(),
    })
    .expect("evaluate");
    assert!((result.frames[0].observations[0].observation.amplitude - 0.2).abs() < 1e-12);
    assert_eq!(frequency(&result), 440.0);
}

#[test]
fn captured_selection_can_remove_partial() {
    let result = evaluate(Transformation::Filter {
        mode: FilterMode::RemoveSelected,
        selection_id: SelectionId::new("sel1").expect("selection"),
        extensions: Extensions::new(),
    })
    .expect("evaluate");
    assert!(result.frames[0].observations.is_empty());
}

#[test]
fn captured_selection_can_keep_partial() {
    let result = evaluate(Transformation::Filter {
        mode: FilterMode::KeepSelected,
        selection_id: SelectionId::new("sel1").expect("selection"),
        extensions: Extensions::new(),
    })
    .expect("evaluate");
    assert_eq!(frequency(&result), 440.0);
}

#[test]
fn set_frequency_and_amplitude_target_captured_partial() {
    let selection = SelectionId::new("sel1").expect("selection");
    let result = evaluate(Transformation::SetFrequency {
        frequency_hz: 333.0,
        selection_id: selection.clone(),
        extensions: Extensions::new(),
    })
    .expect("frequency");
    assert_eq!(frequency(&result), 333.0);
    let result = evaluate(Transformation::SetAmplitude {
        amplitude: 0.25,
        selection_id: selection,
        extensions: Extensions::new(),
    })
    .expect("amplitude");
    assert_eq!(result.frames[0].observations[0].observation.amplitude, 0.25);
}

#[test]
fn quantization_uses_scale_and_reference() {
    let result = evaluate(Transformation::Quantize {
        base_hz: 440.0,
        period_ratio: 2.0,
        degrees_cents: vec![0.0, 200.0],
        tie: TieRule::Lower,
        selection_id: None,
        extensions: Extensions::new(),
    })
    .expect("quantize");
    assert!((frequency(&result) - 440.0).abs() < 1e-9);
}

#[test]
fn invalid_transpose_result_is_an_error() {
    assert!(evaluate(Transformation::Transpose {
        unit: TransposeUnit::Hertz,
        amount: -500.0,
        selection_id: None,
        extensions: Extensions::new(),
    })
    .is_err());
}

#[test]
fn painted_region_includes_boundary() {
    let polygon = [[0.0, 100.0], [1.0, 100.0], [1.0, 1000.0], [0.0, 1000.0]];
    assert!(point_in_polygon([0.0, 440.0], &polygon));
    assert!(point_in_polygon([0.5, 440.0], &polygon));
    assert!(!point_in_polygon([1.5, 440.0], &polygon));
}

#[test]
fn scoped_temporal_result_matches_full_evaluation_and_is_cached() {
    let (mut session, assets) = crate::session::tests::two_chunks();
    let node_id = NodeId::new("temporal_gain").expect("ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").expect("ID")],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Gain {
            multiplier: 0.5,
            selection_id: None,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("multi.spivac");
    save(&path, &session, &assets).expect("save");
    let loaded = LoadedSession::open(path).expect("load");
    let analysis_id = AnalysisId::new("an1").expect("ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
    let scoped = evaluator.evaluate_frames(&node_id, 1, 2).expect("scope");
    let repeated = evaluator.evaluate_frames(&node_id, 1, 2).expect("cache");
    assert!(Arc::ptr_eq(&scoped, &repeated));
    assert!(evaluator.evaluate_frames(&node_id, 2, 1).is_err());
    assert!(evaluator.evaluate_frames(&node_id, 0, 3).is_err());
    assert!(evaluator
        .evaluate_frames(&node_id, 1, 1)
        .expect("empty range")
        .frames
        .is_empty());
    let full = evaluator.evaluate(&node_id).expect("full");
    assert_eq!(scoped.frames, full.frames[1..2]);
    evaluator.clear_cache();
    let recomputed = evaluator
        .evaluate_frames(&node_id, 1, 2)
        .expect("recompute");
    assert_eq!(scoped, recomputed);
    assert!(!Arc::ptr_eq(&scoped, &recomputed));
}

#[test]
fn scoped_freeze_checks_nearest_frame_and_tie() {
    let (mut session, assets) = crate::session::tests::two_chunks();
    if let Transformation::Freeze {
        requested_seconds,
        resolved_frame_index,
        resolved_seconds,
        ..
    } = &mut session.nodes[1].operation
    {
        *requested_seconds = 0.75;
        *resolved_frame_index = 1;
        *resolved_seconds = 1.0;
    } else {
        panic!("expected freeze");
    }

    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("multi.spivac");
    save(&path, &session, &assets).expect("save");
    let loaded = LoadedSession::open(&path).expect("load");
    let analysis_id = AnalysisId::new("an1").expect("ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
    let result = evaluator
        .evaluate(&NodeId::new("node_freeze").expect("ID"))
        .expect("freeze");
    assert_eq!(result.frames[0].frame_index, 1);
    drop(evaluator);
    if let Transformation::Freeze {
        requested_seconds, ..
    } = &mut session.nodes[1].operation
    {
        *requested_seconds = 0.5;
    }
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
    assert!(evaluator
        .evaluate(&NodeId::new("node_freeze").expect("ID"))
        .is_err());
}

#[test]
fn freeze_does_not_read_an_unrelated_corrupt_chunk() {
    let (mut session, mut assets) = crate::session::tests::two_chunks();
    let second = &assets["analyses/an1/chunk-1.jsonl"];
    let mut frame: AnalysisFrame = serde_json::from_slice(second).expect("frame");
    frame.frame_index = 2;
    frame.sample_index = 96_000;
    frame.timestamp_seconds = 2.0;
    frame.observations[0].id = ObservationId::new("obs3").expect("ID");
    let mut bytes = serde_json::to_vec(&frame).expect("JSON");
    bytes.push(b'\n');
    let path = "analyses/an1/chunk-2.jsonl".to_string();
    session.analyses[0].chunks.push(ChunkDescriptor {
        path: path.clone(),
        first_frame: 2,
        frame_count: 1,
        byte_length: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        extensions: Extensions::new(),
    });
    session.analyses[0].frame_count = 3;
    bytes[0] = b'X';
    assets.insert(path, bytes);
    let directory = tempfile::tempdir().expect("directory");
    let archive_path = directory.path().join("corrupt.spivac");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive_path).expect("file"));
    let options = zip::write::SimpleFileOptions::default();
    writer
        .start_file("manifest.json", options)
        .expect("manifest");
    serde_json::to_writer(&mut writer, &session).expect("JSON");
    for (name, data) in assets {
        writer.start_file(name, options).expect("chunk");
        writer.write_all(&data).expect("write");
    }
    writer.finish().expect("finish");
    let loaded = LoadedSession::open(archive_path).expect("load manifest");
    let analysis_id = AnalysisId::new("an1").expect("ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
    assert_eq!(
        evaluator
            .evaluate(&NodeId::new("node_freeze").expect("ID"))
            .expect("freeze")
            .frames[0]
            .frame_index,
        0
    );
    assert!(evaluator
        .evaluate_frames(&NodeId::new("node_source").expect("ID"), 2, 3)
        .is_err());
}

#[test]
fn freeze_rejects_time_beyond_a_run_of_duplicate_timestamps() {
    let (mut session, mut assets) = crate::session::tests::two_chunks();
    let path = "analyses/an1/chunk-1.jsonl";
    let mut frame: AnalysisFrame = serde_json::from_slice(&assets[path]).expect("frame");
    frame.timestamp_seconds = 0.0;
    let mut bytes = serde_json::to_vec(&frame).expect("JSON");
    bytes.push(b'\n');
    let descriptor = &mut session.analyses[0].chunks[1];
    descriptor.byte_length = bytes.len() as u64;
    descriptor.sha256 = format!("{:x}", Sha256::digest(&bytes));
    assets.insert(path.into(), bytes);
    if let Transformation::Freeze {
        requested_seconds, ..
    } = &mut session.nodes[1].operation
    {
        *requested_seconds = 0.1;
    } else {
        panic!("expected freeze");
    }
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("duplicates.spivac");
    save(&path, &session, &assets).expect("save");
    let loaded = LoadedSession::open(path).expect("load");
    let analysis_id = AnalysisId::new("an1").expect("ID");
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("store"),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
    assert!(evaluator
        .evaluate(&NodeId::new("node_freeze").expect("ID"))
        .is_err());
}

#[test]
fn freeze_resolves_across_duplicate_timestamps() {
    let (mut session, mut assets) = crate::session::tests::two_chunks();
    let path = "analyses/an1/chunk-1.jsonl";
    let mut frame: AnalysisFrame = serde_json::from_slice(&assets[path]).expect("frame");
    frame.timestamp_seconds = 0.0;
    let mut bytes = serde_json::to_vec(&frame).expect("JSON");
    bytes.push(b'\n');
    let descriptor = &mut session.analyses[0].chunks[1];
    descriptor.byte_length = bytes.len() as u64;
    descriptor.sha256 = format!("{:x}", Sha256::digest(&bytes));
    assets.insert(path.into(), bytes);

    frame.frame_index = 2;
    frame.sample_index = 96_000;
    frame.timestamp_seconds = 2.0;
    frame.observations[0].id = ObservationId::new("obs3").expect("ID");
    let mut bytes = serde_json::to_vec(&frame).expect("JSON");
    bytes.push(b'\n');
    let path = "analyses/an1/chunk-2.jsonl".to_string();
    session.analyses[0].chunks.push(ChunkDescriptor {
        path: path.clone(),
        first_frame: 2,
        frame_count: 1,
        byte_length: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        extensions: Extensions::new(),
    });
    session.analyses[0].frame_count = 3;
    assets.insert(path, bytes);
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("duplicates.spivac");
    save(&path, &session, &assets).expect("save");
    let loaded = LoadedSession::open(path).expect("load");
    let analysis_id = AnalysisId::new("an1").expect("ID");
    for (time, valid) in [(0.5, true), (1.0, true), (1.5, false), (3.0, false)] {
        if let Transformation::Freeze {
            requested_seconds, ..
        } = &mut session.nodes[1].operation
        {
            *requested_seconds = time;
        } else {
            panic!("expected freeze");
        }
        let stores = BTreeMap::from([(
            analysis_id.clone(),
            loaded.analysis_store(&analysis_id).expect("store"),
        )]);
        let mut evaluator = Evaluator::new(&session, stores).expect("evaluator");
        assert_eq!(
            evaluator
                .evaluate(&NodeId::new("node_freeze").expect("ID"))
                .is_ok(),
            valid,
            "request {time}"
        );
    }
}
