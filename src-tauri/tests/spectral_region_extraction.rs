use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::analysis_engine::PersistableAnalysis;
use spivac::domain::*;
use spivac::evaluation::{ComputedView, Evaluator};
use spivac::session::{save, LoadedSession, Validate};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

fn fixture() -> (Session, BTreeMap<String, Vec<u8>>) {
    let (_, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    let frames = vec![
        frame(
            0,
            0,
            0.0,
            vec![
                observation("obs1", 100.0, "track1"),
                observation("obs2", 200.0, "track2"),
            ],
        ),
        frame(
            1,
            24_000,
            0.5,
            vec![
                observation("obs3", 150.0, "track1"),
                observation("obs4", 300.0, "track2"),
            ],
        ),
        frame(
            2,
            48_000,
            1.0,
            vec![
                observation("obs5", 200.0, "track2"),
                observation("obs6", 400.0, "track3"),
            ],
        ),
        frame(3, 72_000, 1.5, vec![observation("obs7", 300.0, "track3")]),
    ];
    let mut chunk = Vec::new();
    for frame in &frames {
        chunk.extend(serde_json::to_vec(frame).expect("serialize frame"));
        chunk.push(b'\n');
    }

    let analysis = &mut session.analyses[0];
    analysis.track_ids.extend([
        TrackId::new("track2").expect("track ID"),
        TrackId::new("track3").expect("track ID"),
    ]);
    analysis.frame_count = frames.len() as u64;
    analysis.chunks[0].frame_count = frames.len() as u64;
    analysis.chunks[0].byte_length = chunk.len() as u64;
    analysis.chunks[0].sha256 = hex_digest(&chunk);

    (
        session,
        BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk)]),
    )
}

fn frame(
    frame_index: u64,
    sample_index: u64,
    timestamp_seconds: f64,
    observations: Vec<Observation>,
) -> AnalysisFrame {
    AnalysisFrame {
        frame_index,
        sample_index,
        timestamp_seconds,
        observations,
        extensions: BTreeMap::from([(
            "fixture_frame_index".into(),
            serde_json::json!(frame_index),
        )]),
    }
}

fn observation(id: &str, frequency_hz: f64, track_id: &str) -> Observation {
    Observation {
        id: ObservationId::new(id).expect("observation ID"),
        frequency_hz,
        amplitude: frequency_hz / 1_000.0,
        phase_radians: Some(frequency_hz / 100.0),
        track_id: Some(TrackId::new(track_id).expect("track ID")),
        extensions: BTreeMap::from([("fixture_observation".into(), serde_json::json!(true))]),
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn add_region_node(
    session: &mut Session,
    id: &str,
    time_start_seconds: f64,
    time_end_seconds: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
) -> NodeId {
    let node_id = NodeId::new(id).expect("region node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").expect("source node")],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::ExtractRegion {
            time_start_seconds,
            time_end_seconds,
            min_frequency_hz,
            max_frequency_hz,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    node_id
}

fn add_source_node(session: &mut Session, node_id: NodeId, analysis_id: AnalysisId) {
    session.nodes.push(TransformationNode {
        id: node_id,
        kind_version: 1,
        inputs: Vec::new(),
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Source {
            analysis_id,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
}

fn add_frequency_transform(session: &mut Session, input: NodeId, id: &str) -> NodeId {
    let node_id = NodeId::new(id).expect("transform node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![input],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::FrequencyTransform {
            mode: FrequencyTransformMode::Additive { delta_hz: 100.0 },
            selection_id: None,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    node_id
}

fn install_extracted_analysis(
    session: &mut Session,
    assets: &mut BTreeMap<String, Vec<u8>>,
    extracted: PersistableAnalysis,
    source_node_id: NodeId,
) {
    let analysis_id = extracted.analysis.id.clone();
    session.analyses.push(extracted.analysis);
    session
        .project_revisions
        .last_mut()
        .expect("project revision")
        .analysis_ids
        .push(analysis_id.clone());
    add_source_node(session, source_node_id, analysis_id);
    assets.extend(extracted.assets);
}

fn save_and_load(
    path: &std::path::Path,
    session: &Session,
    assets: &BTreeMap<String, Vec<u8>>,
) -> LoadedSession {
    save(path, session, assets).expect("save session");
    LoadedSession::open(path).expect("load session")
}

fn evaluator(loaded: &LoadedSession) -> Evaluator<'_> {
    let mut stores = BTreeMap::new();
    for analysis in &loaded.session.analyses {
        stores.insert(
            analysis.id.clone(),
            loaded.analysis_store(&analysis.id).expect("analysis store"),
        );
    }
    Evaluator::new(&loaded.session, stores).expect("evaluator")
}

fn frame_frequencies(view: &ComputedView) -> Vec<Vec<f64>> {
    view.frames
        .iter()
        .map(|frame| {
            frame
                .observations
                .iter()
                .map(|observation| observation.observation.frequency_hz)
                .collect()
        })
        .collect()
}

#[test]
fn region_graph_uses_inclusive_time_and_frequency_bounds() {
    let (mut session, assets) = fixture();
    let frequency_only = add_region_node(&mut session, "node_frequency", -1.0, 2.0, 150.0, 300.0);
    let time_only = add_region_node(&mut session, "node_time", 0.5, 1.0, 0.0, 1_000.0);
    let combined = add_region_node(&mut session, "node_combined", 0.5, 1.0, 200.0, 300.0);
    let single = add_region_node(&mut session, "node_single", 0.5, 0.5, 150.0, 150.0);
    let entire = add_region_node(&mut session, "node_entire", 0.0, 1.5, 0.0, 1_000.0);

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("region-graph.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);

    let frequency_view = evaluator
        .evaluate(&frequency_only)
        .expect("frequency region");
    assert_eq!(
        frame_frequencies(&frequency_view),
        [vec![200.0], vec![150.0, 300.0], vec![200.0], vec![300.0]]
    );

    let time_view = evaluator.evaluate(&time_only).expect("time region");
    assert_eq!(
        time_view
            .frames
            .iter()
            .map(|frame| (frame.frame_index, frame.timestamp_seconds))
            .collect::<Vec<_>>(),
        [(1, 0.5), (2, 1.0)]
    );
    assert_eq!(
        frame_frequencies(&time_view),
        [vec![150.0, 300.0], vec![200.0, 400.0]]
    );

    let combined_view = evaluator.evaluate(&combined).expect("combined region");
    assert_eq!(
        frame_frequencies(&combined_view),
        [vec![300.0], vec![200.0]]
    );

    let single_view = evaluator
        .evaluate(&single)
        .expect("single observation region");
    assert_eq!(single_view.frames.len(), 1);
    assert_eq!(single_view.frames[0].timestamp_seconds, 0.5);
    assert_eq!(frame_frequencies(&single_view), [vec![150.0]]);

    let entire_view = evaluator.evaluate(&entire).expect("entire analysis region");
    assert_eq!(
        frame_frequencies(&entire_view),
        [
            vec![100.0, 200.0],
            vec![150.0, 300.0],
            vec![200.0, 400.0],
            vec![300.0]
        ]
    );
}

#[test]
fn extracted_analysis_saves_loads_verifies_and_evaluates_as_a_source() {
    let (mut session, mut assets) = fixture();
    let region_node = add_region_node(&mut session, "node_combined", 0.5, 1.0, 200.0, 300.0);
    let directory = tempfile::tempdir().expect("temporary directory");
    let initial_path = directory.path().join("source.spivac");
    let initial = save_and_load(&initial_path, &session, &assets);
    let extracted_id = AnalysisId::new("an_region").expect("analysis ID");
    let extracted = {
        let mut evaluator = evaluator(&initial);
        evaluator
            .extract_region(&region_node, extracted_id.clone())
            .expect("materialize region")
    };

    assert_eq!(extracted.analysis.frame_count, 2);
    assert_eq!(
        extracted.analysis.track_ids,
        [TrackId::new("track2").expect("track ID")]
    );
    assert_eq!(extracted.analysis.chunks.len(), 1);

    let extracted_source = NodeId::new("node_region_source").expect("source node ID");
    install_extracted_analysis(
        &mut session,
        &mut assets,
        extracted,
        extracted_source.clone(),
    );
    let transformed = add_frequency_transform(&mut session, extracted_source.clone(), "node_post");

    let path = directory.path().join("extracted.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut extracted_store = loaded
        .analysis_store(&extracted_id)
        .expect("extracted analysis store");
    extracted_store
        .verify_all()
        .expect("verify extracted analysis");
    let first = extracted_store.frame(0).expect("first extracted frame");
    let second = extracted_store.frame(1).expect("second extracted frame");
    assert_eq!((first.sample_index, first.timestamp_seconds), (24_000, 0.5));
    assert_eq!(
        (second.sample_index, second.timestamp_seconds),
        (48_000, 1.0)
    );
    assert_eq!(first.observations[0].id.as_str(), "obs4");
    assert_eq!(second.observations[0].id.as_str(), "obs5");
    assert_eq!(
        first.observations[0].track_id.as_ref().unwrap().as_str(),
        "track2"
    );
    assert_eq!(
        second.observations[0].track_id.as_ref().unwrap().as_str(),
        "track2"
    );

    let mut evaluator = evaluator(&loaded);
    let extracted_view = evaluator
        .evaluate(&extracted_source)
        .expect("evaluate extracted source");
    assert_eq!(
        frame_frequencies(&extracted_view),
        [vec![300.0], vec![200.0]]
    );
    let transformed_view = evaluator
        .evaluate(&transformed)
        .expect("evaluate operation on extracted analysis");
    assert_eq!(
        frame_frequencies(&transformed_view),
        [vec![400.0], vec![300.0]]
    );
}

#[test]
fn empty_region_results_are_valid_and_persistable() {
    let (mut session, mut assets) = fixture();
    let no_frames = add_region_node(&mut session, "node_no_frames", 2.0, 3.0, 0.0, 1_000.0);
    let no_observations =
        add_region_node(&mut session, "node_no_observations", 0.0, 1.5, 500.0, 600.0);
    let directory = tempfile::tempdir().expect("temporary directory");
    let initial_path = directory.path().join("source.spivac");
    let initial = save_and_load(&initial_path, &session, &assets);
    let (empty_frames, empty_observations) = {
        let mut evaluator = evaluator(&initial);
        (
            evaluator
                .extract_region(
                    &no_frames,
                    AnalysisId::new("an_no_frames").expect("analysis ID"),
                )
                .expect("extract no frames"),
            evaluator
                .extract_region(
                    &no_observations,
                    AnalysisId::new("an_no_observations").expect("analysis ID"),
                )
                .expect("extract no observations"),
        )
    };
    assert_eq!(empty_frames.analysis.frame_count, 0);
    assert!(empty_frames.analysis.chunks.is_empty());
    assert!(empty_frames.assets.is_empty());
    assert_eq!(empty_observations.analysis.frame_count, 4);
    assert!(empty_observations.analysis.track_ids.is_empty());

    install_extracted_analysis(
        &mut session,
        &mut assets,
        empty_frames,
        NodeId::new("node_no_frames_source").expect("source node ID"),
    );
    install_extracted_analysis(
        &mut session,
        &mut assets,
        empty_observations,
        NodeId::new("node_no_observations_source").expect("source node ID"),
    );

    let path = directory.path().join("empty-extractions.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    for id in ["an_no_frames", "an_no_observations"] {
        let analysis_id = AnalysisId::new(id).expect("analysis ID");
        let mut store = loaded
            .analysis_store(&analysis_id)
            .expect("empty analysis store");
        store.verify_all().expect("verify empty analysis");
    }
    let mut evaluator = evaluator(&loaded);
    assert!(evaluator
        .evaluate(&NodeId::new("node_no_frames_source").expect("source node"))
        .expect("evaluate empty source")
        .frames
        .is_empty());
    assert!(frame_frequencies(
        &evaluator
            .evaluate(&NodeId::new("node_no_observations_source").expect("source node"))
            .expect("evaluate empty-observation source")
    )
    .iter()
    .all(Vec::is_empty));
}

#[test]
fn invalid_region_bounds_are_rejected() {
    let (session, _) = fixture();
    let invalid_bounds = [
        (f64::NAN, 1.0, 0.0, 1_000.0),
        (0.0, f64::INFINITY, 0.0, 1_000.0),
        (1.0, 0.0, 0.0, 1_000.0),
        (0.0, 1.0, -1.0, 1_000.0),
        (0.0, 1.0, 0.0, f64::INFINITY),
        (0.0, 1.0, f64::NAN, 1_000.0),
        (0.0, 1.0, 300.0, 200.0),
    ];

    for (time_start_seconds, time_end_seconds, min_frequency_hz, max_frequency_hz) in invalid_bounds
    {
        let mut candidate = session.clone();
        add_region_node(
            &mut candidate,
            "node_invalid_region",
            time_start_seconds,
            time_end_seconds,
            min_frequency_hz,
            max_frequency_hz,
        );
        assert!(candidate.validate().is_err());
    }
}

#[test]
fn extracted_analysis_ids_cannot_collide_with_other_session_objects() {
    let (mut session, assets) = fixture();
    let target = add_region_node(&mut session, "node_region", 0.0, 1.5, 0.0, 1_000.0);
    let directory = tempfile::tempdir().expect("temporary directory");
    let loaded = save_and_load(&directory.path().join("region.spivac"), &session, &assets);

    let error = evaluator(&loaded)
        .extract_region(
            &target,
            AnalysisId::new("node_region").expect("analysis ID"),
        )
        .expect_err("existing object ID must be rejected");

    assert!(error
        .to_string()
        .contains("object ID node_region already exists"));
}
