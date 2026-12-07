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
fn extracted_frames_are_split_into_consecutive_size_limited_chunks() {
    let analysis_id = AnalysisId::new("extracted").expect("analysis ID");
    let frames = (0..3)
        .map(|frame_index| AnalysisFrame {
            frame_index,
            sample_index: frame_index * 100,
            timestamp_seconds: frame_index as f64 * 0.01,
            observations: Vec::new(),
            extensions: Extensions::new(),
        })
        .collect::<Vec<_>>();

    let EncodedAnalysis { chunks, assets } =
        encode_analysis_frames_with_limit(&analysis_id, &frames, 100).expect("encode chunks");

    assert_eq!(chunks.len(), 3);
    assert_eq!(
        chunks
            .iter()
            .map(|chunk| (chunk.first_frame, chunk.frame_count))
            .collect::<Vec<_>>(),
        vec![(0, 1), (1, 1), (2, 1)]
    );
    assert_eq!(assets.len(), 3);
    for (index, chunk) in chunks.iter().enumerate() {
        let bytes = assets.get(&chunk.path).expect("chunk asset");
        assert!(bytes.len() <= 100);
        assert_eq!(chunk.byte_length, bytes.len() as u64);
        let frame: AnalysisFrame =
            serde_json::from_slice(bytes.strip_suffix(b"\n").expect("newline")).expect("frame");
        assert_eq!(frame.frame_index, index as u64);
    }
}

#[test]
fn correspondence_assignment_beats_greedy_pairing() {
    let statistics = |mean_frequency_hz| TrackStatistics {
        count: 1,
        mean_frequency_hz,
        min_frequency_hz: mean_frequency_hz,
        max_frequency_hz: mean_frequency_hz,
        start_seconds: 0.0,
        end_seconds: 2.0,
    };
    let source = BTreeMap::from([
        (
            TrackId::new("source_100").expect("track ID"),
            statistics(100.0),
        ),
        (
            TrackId::new("source_110").expect("track ID"),
            statistics(110.0),
        ),
    ]);
    let target = BTreeMap::from([
        (
            TrackId::new("target_109").expect("track ID"),
            statistics(109.0),
        ),
        (
            TrackId::new("target_120").expect("track ID"),
            statistics(120.0),
        ),
    ]);

    let assignments =
        assign_correspondence_tracks(&source, &target, 25.0, 1.0).expect("assign tracks");
    let assignments = assignments
        .into_iter()
        .map(|(source, target, _)| (source, target))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        assignments[&TrackId::new("source_100").unwrap()],
        TrackId::new("target_109").unwrap()
    );
    assert_eq!(
        assignments[&TrackId::new("source_110").unwrap()],
        TrackId::new("target_120").unwrap()
    );

    let hungarian_cost = 9.0 / 25.0 + 10.0 / 25.0;
    let greedy_cost = 1.0 / 25.0 + 20.0 / 25.0;
    assert!(hungarian_cost < greedy_cost);
}

#[test]
fn correspondence_cost_uses_frequency_range_and_duration() {
    let statistics = |range: f64, duration: f64| TrackStatistics {
        count: 1,
        mean_frequency_hz: 100.0,
        min_frequency_hz: 100.0 - range / 2.0,
        max_frequency_hz: 100.0 + range / 2.0,
        start_seconds: 0.0,
        end_seconds: duration,
    };
    let source = BTreeMap::from([
        (
            TrackId::new("source_wide").expect("track ID"),
            statistics(20.0, 5.0),
        ),
        (
            TrackId::new("source_narrow").expect("track ID"),
            statistics(2.0, 5.0),
        ),
    ]);
    let target = BTreeMap::from([
        (
            TrackId::new("target_wide").expect("track ID"),
            statistics(18.0, 5.0),
        ),
        (
            TrackId::new("target_narrow").expect("track ID"),
            statistics(3.0, 5.0),
        ),
    ]);
    let range_assignments =
        assign_correspondence_tracks(&source, &target, 0.0, 1.0).expect("range matching");
    let range_pairs: BTreeMap<_, _> = range_assignments
        .into_iter()
        .map(|(source, target, _)| (source, target))
        .collect();
    assert_eq!(
        range_pairs[&TrackId::new("source_wide").unwrap()],
        TrackId::new("target_wide").unwrap()
    );
    assert_eq!(
        range_pairs[&TrackId::new("source_narrow").unwrap()],
        TrackId::new("target_narrow").unwrap()
    );

    let source_durations = BTreeMap::from([
        (
            TrackId::new("source_short").expect("track ID"),
            statistics(0.0, 1.0),
        ),
        (
            TrackId::new("source_long").expect("track ID"),
            statistics(0.0, 10.0),
        ),
    ]);
    let target_durations = BTreeMap::from([
        (
            TrackId::new("target_short").expect("track ID"),
            statistics(0.0, 2.0),
        ),
        (
            TrackId::new("target_long").expect("track ID"),
            statistics(0.0, 9.0),
        ),
    ]);
    let duration_assignments =
        assign_correspondence_tracks(&source_durations, &target_durations, 0.0, 20.0)
            .expect("duration matching");
    let duration_pairs: BTreeMap<_, _> = duration_assignments
        .into_iter()
        .map(|(source, target, _)| (source, target))
        .collect();
    assert_eq!(
        duration_pairs[&TrackId::new("source_short").unwrap()],
        TrackId::new("target_short").unwrap()
    );
    assert_eq!(
        duration_pairs[&TrackId::new("source_long").unwrap()],
        TrackId::new("target_long").unwrap()
    );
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
    evaluator.clear_cache().expect("clear cache");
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

#[test]
fn scoped_captured_selection_resolves_members_outside_requested_frame() {
    let (mut session, assets) = crate::session::tests::two_chunks();
    session.selections[0].anchor_node_id = NodeId::new("node_source").unwrap();
    let target = NodeId::new("temporal_gain").unwrap();
    session.nodes.push(TransformationNode {
        id: target.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").unwrap()],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Gain {
            multiplier: 0.5,
            selection_id: Some(session.selections[0].id.clone()),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("captured.spivac");
    save(&path, &session, &assets).unwrap();
    let loaded = LoadedSession::open(path).unwrap();
    let analysis_id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).unwrap(),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).unwrap();
    let scoped = evaluator.evaluate_frames(&target, 1, 2).unwrap();
    assert_eq!(
        scoped.frames,
        evaluator.evaluate(&target).unwrap().frames[1..2]
    );
    assert_eq!(scoped.frames[0].observations[0].observation.amplitude, 0.5);
}

#[test]
fn scoped_captured_selection_rejects_missing_member() {
    let (mut session, assets) = crate::session::tests::two_chunks();
    session.selections[0].anchor_node_id = NodeId::new("node_source").unwrap();
    if let SelectionDefinition::Captured { members, .. } = &mut session.selections[0].definition {
        members[0] = ElementRef::Observation {
            analysis_id: AnalysisId::new("an1").unwrap(),
            observation_id: ObservationId::new("missing").unwrap(),
            extensions: Extensions::new(),
        };
    }
    let target = NodeId::new("temporal_gain").unwrap();
    session.nodes.push(TransformationNode {
        id: target.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").unwrap()],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Gain {
            multiplier: 0.5,
            selection_id: Some(session.selections[0].id.clone()),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("missing-member.spivac");
    save(&path, &session, &assets).unwrap();
    let loaded = LoadedSession::open(path).unwrap();
    let analysis_id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).unwrap(),
    )]);
    let mut evaluator = Evaluator::new(&session, stores).unwrap();
    let error = evaluator.evaluate_frames(&target, 1, 2).unwrap_err();
    assert!(error.to_string().contains("unresolved member"), "{error}");
}

#[test]
fn shared_cache_reuses_unchanged_ancestors_across_revisions() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let analysis_id = session.analyses[0].id.clone();
    let stores = || {
        BTreeMap::from([(
            analysis_id.clone(),
            loaded.analysis_store(&analysis_id).unwrap(),
        )])
    };
    let cache = EvaluationCache::default();
    let freeze = NodeId::new("node_freeze").unwrap();
    let mut first = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let original = first.evaluate(&freeze).unwrap();
    let mut revision = session.clone();
    let mut node = revision.nodes[2].clone();
    node.id = NodeId::new("alternative").unwrap();
    if let Transformation::Transpose { amount, .. } = &mut node.operation {
        *amount = 12.0;
    }
    revision.nodes.push(node);
    let mut second = Evaluator::with_cache(&revision, stores(), cache.clone()).unwrap();
    assert!(Arc::ptr_eq(&original, &second.evaluate(&freeze).unwrap()));
    assert!(
        (frequency(
            &second
                .evaluate(&NodeId::new("alternative").unwrap())
                .unwrap()
        ) - 880.0)
            .abs()
            < 1e-10
    );
    assert!(cache.stats().unwrap().hits > 0);
}

#[test]
fn shared_cache_invalidates_changed_node_dependencies() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let analysis_id = session.analyses[0].id.clone();
    let stores = || {
        BTreeMap::from([(
            analysis_id.clone(),
            loaded.analysis_store(&analysis_id).unwrap(),
        )])
    };
    let cache = EvaluationCache::default();
    let target = NodeId::new("node_transpose").unwrap();
    let mut first = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let original = first.evaluate(&target).unwrap();
    let mut changed = session.clone();
    if let Transformation::Transpose { amount, .. } = &mut changed.nodes[2].operation {
        *amount = 12.0;
    }
    let mut second = Evaluator::with_cache(&changed, stores(), cache).unwrap();
    let new = second.evaluate(&target).unwrap();
    assert!(!Arc::ptr_eq(&original, &new));
    assert!((frequency(&new) - 880.0).abs() < 1e-10);
}

#[test]
fn zero_budget_cache_recomputes_without_changing_results() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let analysis_id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).unwrap(),
    )]);
    let cache = EvaluationCache::new(0);
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let id = NodeId::new("node_transpose").unwrap();
    let first = evaluator.evaluate(&id).unwrap();
    let second = evaluator.evaluate(&id).unwrap();
    assert_eq!(first, second);
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(cache.stats().unwrap().entries, 0);
}

#[test]
fn shared_cache_invalidates_changed_selection() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = || BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let cache = EvaluationCache::default();
    let target = NodeId::new("node_transpose").unwrap();
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let old = evaluator.evaluate(&target).unwrap();
    let mut changed = session.clone();
    if let SelectionDefinition::Captured { members, .. } = &mut changed.selections[0].definition {
        members.clear();
    }
    let mut evaluator = Evaluator::with_cache(&changed, stores(), cache).unwrap();
    let result = evaluator.evaluate(&target).unwrap();
    assert_eq!(frequency(&result), 440.0);
    assert!(!Arc::ptr_eq(&old, &result));
}

#[test]
fn shared_cache_invalidates_changed_analysis_content() {
    let (session, assets) = crate::session::tests::example();
    let directory = tempfile::tempdir().unwrap();
    let first_path = directory.path().join("first.spivac");
    save(&first_path, &session, &assets).unwrap();
    let first = LoadedSession::open(first_path).unwrap();
    let cache = EvaluationCache::default();
    let id = session.analyses[0].id.clone();
    let target = NodeId::new("node_freeze").unwrap();
    let stores = BTreeMap::from([(id.clone(), first.analysis_store(&id).unwrap())]);
    let original = Evaluator::with_cache(&session, stores, cache.clone())
        .unwrap()
        .evaluate(&target)
        .unwrap();

    let mut changed = session.clone();
    let mut assets = assets;
    let path = changed.analyses[0].chunks[0].path.clone();
    let mut frame: AnalysisFrame = serde_json::from_slice(&assets[&path]).unwrap();
    frame.observations[0].frequency_hz = 660.0;
    let mut bytes = serde_json::to_vec(&frame).unwrap();
    bytes.push(b'\n');
    changed.analyses[0].chunks[0].sha256 = format!("{:x}", Sha256::digest(&bytes));
    changed.analyses[0].chunks[0].byte_length = bytes.len() as u64;
    assets.insert(path, bytes);
    let second_path = directory.path().join("second.spivac");
    save(&second_path, &changed, &assets).unwrap();
    let second = LoadedSession::open(second_path).unwrap();
    let stores = BTreeMap::from([(id.clone(), second.analysis_store(&id).unwrap())]);
    let updated = Evaluator::with_cache(&changed, stores, cache)
        .unwrap()
        .evaluate(&target)
        .unwrap();
    assert_eq!(frequency(&updated), 660.0);
    assert!(!Arc::ptr_eq(&original, &updated));
}

#[test]
fn cache_hit_does_not_hide_missing_analysis_store() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let id = session.analyses[0].id.clone();
    let cache = EvaluationCache::default();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let target = NodeId::new("node_freeze").unwrap();
    Evaluator::with_cache(&session, stores, cache.clone())
        .unwrap()
        .evaluate(&target)
        .unwrap();
    let mut missing = Evaluator::with_cache(&session, BTreeMap::new(), cache).unwrap();
    assert!(missing
        .evaluate(&target)
        .unwrap_err()
        .to_string()
        .contains("missing analysis store"));
}

#[test]
fn loaded_snapshot_survives_archive_removal_but_reload_fails() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let target = NodeId::new("node_freeze").unwrap();
    let mut evaluator = Evaluator::new(&session, stores).unwrap();
    let before = evaluator.evaluate(&target).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(*evaluator.evaluate(&target).unwrap(), *before);
    assert!(LoadedSession::open(&path).is_err());
}

#[test]
fn replaced_corrupt_archive_is_rejected_after_reload() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let target = NodeId::new("node_freeze").unwrap();
    let cache = EvaluationCache::default();
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let before = evaluator.evaluate(&target).unwrap();
    let (_, mut assets) = crate::session::tests::example();
    assets.get_mut("analyses/an1/chunk-0.jsonl").unwrap()[0] = b'X';
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut writer, &session).unwrap();
    for (name, data) in assets {
        writer.start_file(name, options).unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.start_file("extra", options).unwrap();
    writer.write_all(b"changed archive").unwrap();
    writer.finish().unwrap();
    assert_eq!(*evaluator.evaluate(&target).unwrap(), *before);
    let reloaded = LoadedSession::open(&path).unwrap();
    let stores = BTreeMap::from([(id.clone(), reloaded.analysis_store(&id).unwrap())]);
    assert!(Evaluator::with_cache(&reloaded.session, stores, cache)
        .unwrap()
        .evaluate(&target)
        .is_err());
}

#[test]
fn cached_snapshot_survives_same_size_corruption_and_reload_rejects_it() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let (_, mut assets) = crate::session::tests::example();
    let archive_bytes = |assets: &BTreeMap<String, Vec<u8>>| {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        writer.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(&mut writer, &session).unwrap();
        for (name, data) in assets {
            writer.start_file(name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    let original = archive_bytes(&assets);
    std::fs::write(&path, &original).unwrap();
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let cache = EvaluationCache::default();
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let target = NodeId::new("node_freeze").unwrap();
    let before = evaluator.evaluate(&target).unwrap();
    let metadata = std::fs::metadata(&path).unwrap();
    let modified = metadata.modified().unwrap();
    assets.get_mut("analyses/an1/chunk-0.jsonl").unwrap()[0] = b'X';
    let corrupted = archive_bytes(&assets);
    assert_eq!(original.len(), corrupted.len());
    std::fs::write(&path, corrupted).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    let current = std::fs::metadata(&path).unwrap();
    assert_eq!(current.len(), metadata.len());
    assert_eq!(current.modified().unwrap(), modified);
    assert_eq!(*evaluator.evaluate(&target).unwrap(), *before);
    let reloaded = LoadedSession::open(&path).unwrap();
    let stores = BTreeMap::from([(id.clone(), reloaded.analysis_store(&id).unwrap())]);
    let old_stats = cache.stats().unwrap();
    assert!(
        Evaluator::with_cache(&reloaded.session, stores, cache.clone())
            .unwrap()
            .evaluate(&target)
            .is_err()
    );
    assert!(cache.stats().unwrap().misses > old_stats.misses);
}

#[test]
fn cached_chunk_survives_same_size_corruption_and_reload_rejects_it() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let loaded = LoadedSession::open(&path).unwrap();
    let mut store = loaded.analysis_store(&session.analyses[0].id).unwrap();
    let before = store.frame(0).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.fill(0);
    std::fs::write(&path, bytes).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    store.clear_cache();
    assert_eq!(store.frame(0).unwrap(), before);
    assert!(LoadedSession::open(&path).is_err());
}

#[test]
fn scoped_snapshot_survives_replacement_and_reload_rejects_it() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let cache = EvaluationCache::default();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let target = NodeId::new("node_source").unwrap();
    let before = evaluator.evaluate_frames(&target, 0, 1).unwrap();
    let metadata = std::fs::metadata(&path).unwrap();
    let modified = metadata.modified().unwrap();
    let replacement = directory.path().join("replacement.spivac");
    std::fs::write(&replacement, vec![0; metadata.len() as usize]).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&replacement)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    std::fs::rename(&replacement, &path).unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(*evaluator.evaluate_frames(&target, 0, 1).unwrap(), *before);
    assert!(LoadedSession::open(&path).is_err());
}

#[test]
fn manifest_only_mutation_is_adopted_after_reload() {
    let (session, assets) = crate::session::tests::example();
    let archive_bytes = |session: &Session| {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(&mut writer, session).unwrap();
        for (name, data) in &assets {
            writer.start_file(name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("session.spivac");
    let initial = archive_bytes(&session);
    std::fs::write(&path, &initial).unwrap();
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let cache = EvaluationCache::default();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let target = NodeId::new("node_transpose").unwrap();
    let before = evaluator.evaluate(&target).unwrap();

    let mut changed = session.clone();
    if let Transformation::Transpose { amount, .. } = &mut changed.nodes[2].operation {
        *amount = 8.0;
    } else {
        panic!("fixture must contain transpose");
    }
    let replacement = archive_bytes(&changed);
    assert_eq!(initial.len(), replacement.len());
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::write(&path, replacement).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );

    let result = evaluator.evaluate(&target).unwrap();
    assert_eq!(*before, *result);
    assert!(Arc::ptr_eq(&before, &result));
    drop(evaluator);
    let reloaded = LoadedSession::open(&path).unwrap();
    let stores = BTreeMap::from([(id.clone(), reloaded.analysis_store(&id).unwrap())]);
    let old_stats = cache.stats().unwrap();
    let result = Evaluator::with_cache(&reloaded.session, stores, cache.clone())
        .unwrap()
        .evaluate(&target)
        .unwrap();
    assert!((frequency(&result) - 440.0 * 2.0_f64.powf(8.0 / 12.0)).abs() < 1e-10);
    assert!(cache.stats().unwrap().misses > old_stats.misses);
}

#[test]
fn new_snapshot_uses_archive_content_not_size_or_mtime_for_cache_identity() {
    let (session, assets) = crate::session::tests::example();
    let archive_bytes = |comment: &str| {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer.set_comment(comment);
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(&mut writer, &session).unwrap();
        for (name, data) in &assets {
            writer.start_file(name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    };
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("session.spivac");
    let initial = archive_bytes("a");
    let replacement = archive_bytes("b");
    assert_eq!(initial.len(), replacement.len());
    std::fs::write(&path, initial).unwrap();
    let loaded = LoadedSession::open(&path).unwrap();
    let id = session.analyses[0].id.clone();
    let cache = EvaluationCache::default();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let target = NodeId::new("node_freeze").unwrap();
    let mut evaluator = Evaluator::with_cache(&loaded.session, stores, cache.clone()).unwrap();
    let before = evaluator.evaluate(&target).unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    std::fs::write(&path, replacement).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_times(std::fs::FileTimes::new().set_modified(modified))
        .unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    assert!(Arc::ptr_eq(&before, &evaluator.evaluate(&target).unwrap()));
    let reloaded = LoadedSession::open(&path).unwrap();
    let stores = BTreeMap::from([(id.clone(), reloaded.analysis_store(&id).unwrap())]);
    let stats = cache.stats().unwrap();
    let after = Evaluator::with_cache(&reloaded.session, stores, cache.clone())
        .unwrap()
        .evaluate(&target)
        .unwrap();
    assert_eq!(*before, *after);
    assert!(!Arc::ptr_eq(&before, &after));
    assert!(cache.stats().unwrap().misses > stats.misses);
}

#[test]
fn snapshot_assets_remain_saveable_after_archive_changes() {
    let (directory, session) = example();
    let path = directory.path().join("input.spivac");
    let loaded = LoadedSession::open(&path).unwrap();
    std::fs::write(&path, b"corrupted after opening").unwrap();
    let saved = directory.path().join("restored.spivac");
    crate::session::save(&saved, &session, &loaded.assets()).unwrap();
    let reloaded = LoadedSession::open(saved).unwrap();
    let mut store = reloaded.analysis_store(&session.analyses[0].id).unwrap();
    assert_eq!(store.frame(0).unwrap().frame_index, 0);
}

#[test]
fn evicted_views_remain_usable_and_recompute_identically() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = || BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let warmup = EvaluationCache::default();
    let freeze = NodeId::new("node_freeze").unwrap();
    Evaluator::with_cache(&session, stores(), warmup.clone())
        .unwrap()
        .evaluate(&freeze)
        .unwrap();
    let budget = warmup.stats().unwrap().estimated_bytes;
    let cache = EvaluationCache::new(budget);
    let mut evaluator = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    let pinned = evaluator.evaluate(&freeze).unwrap();
    let transformed = evaluator
        .evaluate(&NodeId::new("node_transpose").unwrap())
        .unwrap();
    assert!(cache.stats().unwrap().evictions > 0);
    assert!(cache.stats().unwrap().estimated_bytes <= budget);
    assert_eq!(frequency(&pinned), 440.0);
    cache.clear().unwrap();
    assert_eq!(
        *evaluator
            .evaluate(&NodeId::new("node_transpose").unwrap())
            .unwrap(),
        *transformed
    );
}

#[test]
fn scoped_captured_selection_does_not_read_unneeded_chunk() {
    let (mut session, mut assets) = crate::session::tests::two_chunks();
    session.selections[0].anchor_node_id = NodeId::new("node_source").unwrap();
    let target = NodeId::new("temporal_gain").unwrap();
    session.nodes.push(TransformationNode {
        id: target.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").unwrap()],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Gain {
            multiplier: 0.5,
            selection_id: Some(session.selections[0].id.clone()),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    assets.get_mut("analyses/an1/chunk-1.jsonl").unwrap()[0] = b'X';
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("corrupt.spivac");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.start_file("manifest.json", options).unwrap();
    serde_json::to_writer(&mut writer, &session).unwrap();
    for (name, data) in assets {
        writer.start_file(name, options).unwrap();
        writer.write_all(&data).unwrap();
    }
    writer.finish().unwrap();
    let loaded = LoadedSession::open(path).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let mut evaluator = Evaluator::new(&session, stores).unwrap();
    assert_eq!(
        evaluator.evaluate_frames(&target, 0, 1).unwrap().frames[0].observations[0]
            .observation
            .amplitude,
        0.25
    );
    assert!(evaluator.evaluate_frames(&target, 1, 2).is_err());
}

#[test]
fn changing_upstream_node_invalidates_cached_descendants() {
    let (directory, mut session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let target = NodeId::new("downstream_gain").unwrap();
    session.nodes.push(TransformationNode {
        id: target.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_transpose").unwrap()],
        enabled: true,
        output_kind: MaterialKind::Static,
        operation: Transformation::Gain {
            multiplier: 0.5,
            selection_id: None,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let id = session.analyses[0].id.clone();
    let stores = || BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let cache = EvaluationCache::default();
    let original = Evaluator::with_cache(&session, stores(), cache.clone())
        .unwrap()
        .evaluate(&target)
        .unwrap();
    let mut changed = session.clone();
    changed.nodes[2].enabled = false;
    let unchanged = Evaluator::with_cache(&changed, stores(), cache)
        .unwrap()
        .evaluate(&target)
        .unwrap();
    assert_eq!(frequency(&unchanged), 440.0);
    assert!(!Arc::ptr_eq(&original, &unchanged));
}

#[test]
fn transpose_variants_share_quantized_and_frozen_ancestors() {
    let (directory, mut session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let quantize_id = NodeId::new("quantize").unwrap();
    session.nodes.push(TransformationNode {
        id: quantize_id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_freeze").unwrap()],
        enabled: true,
        output_kind: MaterialKind::Static,
        operation: Transformation::Quantize {
            base_hz: 440.0,
            period_ratio: 2.0,
            degrees_cents: vec![0.0, 100.0],
            tie: TieRule::Lower,
            selection_id: None,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    for (name, amount) in [("alpha", 12.0), ("beta", -12.0)] {
        session.nodes.push(TransformationNode {
            id: NodeId::new(name).unwrap(),
            kind_version: 1,
            inputs: vec![quantize_id.clone()],
            enabled: true,
            output_kind: MaterialKind::Static,
            operation: Transformation::Transpose {
                unit: TransposeUnit::Semitones,
                amount,
                selection_id: None,
                extensions: Extensions::new(),
            },
            extensions: Extensions::new(),
        });
    }
    let id = session.analyses[0].id.clone();
    let stores = BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let cache = EvaluationCache::default();
    let mut evaluator = Evaluator::with_cache(&session, stores, cache.clone()).unwrap();
    let alpha = evaluator.evaluate(&NodeId::new("alpha").unwrap()).unwrap();
    let quantized = evaluator.evaluate(&quantize_id).unwrap();
    let hits = cache.stats().unwrap().hits;
    let beta = evaluator.evaluate(&NodeId::new("beta").unwrap()).unwrap();
    assert!(cache.stats().unwrap().hits > hits);
    assert!(Arc::ptr_eq(
        &quantized,
        &evaluator.evaluate(&quantize_id).unwrap()
    ));
    assert!((frequency(&alpha) - 880.0).abs() < 1e-10);
    assert!((frequency(&beta) - 220.0).abs() < 1e-10);
}

#[test]
#[ignore = "manual cache performance measurement"]
fn measure_warm_and_uncached_frozen_evaluation() {
    let (directory, session) = example();
    let loaded = LoadedSession::open(directory.path().join("input.spivac")).unwrap();
    let id = session.analyses[0].id.clone();
    let stores = || BTreeMap::from([(id.clone(), loaded.analysis_store(&id).unwrap())]);
    let target = NodeId::new("node_transpose").unwrap();
    let cache = EvaluationCache::default();
    let mut warm = Evaluator::with_cache(&session, stores(), cache.clone()).unwrap();
    warm.evaluate(&target).unwrap();
    let started = std::time::Instant::now();
    for _ in 0..500 {
        std::hint::black_box(warm.evaluate(&target).unwrap());
    }
    let warm_elapsed = started.elapsed();
    let mut cold = Evaluator::with_cache(&session, stores(), EvaluationCache::new(0)).unwrap();
    let started = std::time::Instant::now();
    for _ in 0..500 {
        std::hint::black_box(cold.evaluate(&target).unwrap());
    }
    println!(
        "500 warm evaluations: {warm_elapsed:?}; 500 uncached: {:?}; cache: {:?}",
        started.elapsed(),
        cache.stats().unwrap()
    );
}
