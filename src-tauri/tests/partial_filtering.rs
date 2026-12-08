use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::{ComputedFrame, Evaluator};
use spivac::session::{save, LoadedSession, Validate};
use std::collections::BTreeMap;
use std::path::Path;

#[path = "support/session_example.rs"]
mod session_example;

fn fixture() -> (Session, BTreeMap<String, Vec<u8>>) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    let mut frame: AnalysisFrame = from_str(&chunk).expect("documented frame");
    frame.observations[0].frequency_hz = 220.0;
    frame.observations[0].amplitude = 0.25;
    frame.observations.extend([
        observation("obs2", 440.0, 0.5, "track2"),
        observation("obs3", 880.0, 0.75, "track3"),
        observation("obs4", 1_760.0, 1.0, "track4"),
    ]);
    let mut chunk = serde_json::to_vec(&frame).expect("serialize frame");
    chunk.push(b'\n');

    let analysis = &mut session.analyses[0];
    analysis.track_ids.extend([
        TrackId::new("track2").expect("track ID"),
        TrackId::new("track3").expect("track ID"),
        TrackId::new("track4").expect("track ID"),
    ]);
    analysis.chunks[0].byte_length = chunk.len() as u64;
    analysis.chunks[0].sha256 = hex_digest(&chunk);

    (
        session,
        BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk)]),
    )
}

fn observation(id: &str, frequency_hz: f64, amplitude: f64, track_id: &str) -> Observation {
    Observation {
        id: ObservationId::new(id).expect("observation ID"),
        frequency_hz,
        amplitude,
        phase_radians: None,
        track_id: Some(TrackId::new(track_id).expect("track ID")),
        extensions: BTreeMap::new(),
    }
}

fn save_and_load(
    path: &Path,
    session: &Session,
    assets: &BTreeMap<String, Vec<u8>>,
) -> LoadedSession {
    save(path, session, assets).expect("save session");
    LoadedSession::open(path).expect("load session")
}

fn add_filter(
    session: &mut Session,
    id: &str,
    name: &str,
    anchor_node_id: NodeId,
    rule: SelectionRule,
) -> NodeId {
    let selection_id = SelectionId::new(format!("selection_{id}")).expect("selection ID");
    session.selections.push(Selection {
        id: selection_id.clone(),
        name: name.into(),
        anchor_node_id: anchor_node_id.clone(),
        domain: SelectionDomain::Observations,
        definition: SelectionDefinition::Live {
            rule,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    add_filter_node(session, id, selection_id, anchor_node_id)
}

fn add_filter_node(
    session: &mut Session,
    id: &str,
    selection_id: SelectionId,
    input_node_id: NodeId,
) -> NodeId {
    let node_id = NodeId::new(id).expect("filter node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![input_node_id],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Filter {
            mode: FilterMode::KeepSelected,
            selection_id,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    node_id
}

fn add_captured_filter(session: &mut Session, selection: Selection, node_id: &str) -> NodeId {
    let selection_id = selection.id.clone();
    let input_node_id = selection.anchor_node_id.clone();
    session.selections.push(selection);
    add_filter_node(session, node_id, selection_id, input_node_id)
}

fn frequency_range(min_hz: f64, max_hz: f64) -> SelectionRule {
    SelectionRule::FrequencyRange {
        version: 1,
        min_hz,
        max_hz,
        extensions: BTreeMap::new(),
    }
}

fn amplitude_threshold(min_amplitude: f64) -> SelectionRule {
    SelectionRule::AmplitudeThreshold {
        version: 1,
        min_amplitude,
        extensions: BTreeMap::new(),
    }
}

fn observation_ids(frame: &ComputedFrame) -> Vec<String> {
    frame
        .observations
        .iter()
        .map(|observation| observation.observation.id.as_str().to_owned())
        .collect()
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn live_frequency_and_amplitude_filters_include_boundaries_and_round_trip() {
    let (mut session, assets) = fixture();
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let original = save_and_load(&original_path, &session, &assets);
    let analysis_id = session.analyses[0].id.clone();
    let store = original
        .analysis_store(&analysis_id)
        .expect("analysis store");

    let selected_tracks = store
        .select_tracks(
            SelectionId::new("selected_tracks").expect("selection ID"),
            "Selected tracks",
            NodeId::new("node_source").expect("anchor"),
            &[
                TrackId::new("track2").expect("track ID"),
                TrackId::new("track3").expect("track ID"),
            ],
        )
        .expect("select tracks");
    let selected_tracks_node =
        add_captured_filter(&mut session, selected_tracks, "node_selected_tracks");
    let selected_tracks_amplitude_node = add_filter(
        &mut session,
        "node_selected_tracks_amplitude",
        "Filter selected tracks by amplitude",
        selected_tracks_node,
        amplitude_threshold(0.75),
    );

    let frequency_boundary_node = add_filter(
        &mut session,
        "node_frequency_boundary",
        "Inclusive frequency boundaries",
        NodeId::new("node_source").expect("anchor"),
        frequency_range(440.0, 880.0),
    );
    let frequency_none_node = add_filter(
        &mut session,
        "node_frequency_none",
        "No frequencies match",
        NodeId::new("node_source").expect("anchor"),
        frequency_range(2_000.0, 3_000.0),
    );
    let frequency_all_node = add_filter(
        &mut session,
        "node_frequency_all",
        "All frequencies match",
        NodeId::new("node_source").expect("anchor"),
        frequency_range(0.0, 2_000.0),
    );
    let amplitude_boundary_node = add_filter(
        &mut session,
        "node_amplitude_boundary",
        "Inclusive amplitude boundary",
        NodeId::new("node_source").expect("anchor"),
        amplitude_threshold(0.5),
    );
    let amplitude_none_node = add_filter(
        &mut session,
        "node_amplitude_none",
        "No amplitudes match",
        NodeId::new("node_source").expect("anchor"),
        amplitude_threshold(1.01),
    );
    let amplitude_all_node = add_filter(
        &mut session,
        "node_amplitude_all",
        "All amplitudes match",
        NodeId::new("node_source").expect("anchor"),
        amplitude_threshold(0.25),
    );

    let empty_selection = store
        .select_tracks(
            SelectionId::new("empty_track_set").expect("selection ID"),
            "Empty track set",
            NodeId::new("node_source").expect("anchor"),
            &[],
        )
        .expect("empty track set");
    let empty_node = add_captured_filter(&mut session, empty_selection, "node_empty_input");
    let empty_amplitude_node = add_filter(
        &mut session,
        "node_empty_amplitude",
        "Filter empty input",
        empty_node,
        amplitude_threshold(0.0),
    );

    let path = directory.path().join("filtered.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = Evaluator::new(
        &loaded.session,
        BTreeMap::from([(
            analysis_id.clone(),
            loaded
                .analysis_store(&analysis_id)
                .expect("analysis store after reload"),
        )]),
    )
    .expect("evaluator");

    let frequency_boundary = evaluator
        .evaluate(&frequency_boundary_node)
        .expect("frequency boundary filter");
    assert_eq!(
        observation_ids(&frequency_boundary.frames[0]),
        ["obs2", "obs3"]
    );
    let frequency_none = evaluator
        .evaluate(&frequency_none_node)
        .expect("frequency no-match filter");
    assert!(frequency_none.frames[0].observations.is_empty());
    let frequency_all = evaluator
        .evaluate(&frequency_all_node)
        .expect("frequency all-match filter");
    assert_eq!(
        observation_ids(&frequency_all.frames[0]),
        ["obs1", "obs2", "obs3", "obs4"]
    );

    let amplitude_boundary = evaluator
        .evaluate(&amplitude_boundary_node)
        .expect("amplitude boundary filter");
    assert_eq!(
        observation_ids(&amplitude_boundary.frames[0]),
        ["obs2", "obs3", "obs4"]
    );
    let amplitude_none = evaluator
        .evaluate(&amplitude_none_node)
        .expect("amplitude no-match filter");
    assert!(amplitude_none.frames[0].observations.is_empty());
    let amplitude_all = evaluator
        .evaluate(&amplitude_all_node)
        .expect("amplitude all-match filter");
    assert_eq!(
        observation_ids(&amplitude_all.frames[0]),
        ["obs1", "obs2", "obs3", "obs4"]
    );

    let selected_tracks_amplitude = evaluator
        .evaluate(&selected_tracks_amplitude_node)
        .expect("filter selected tracks");
    assert_eq!(
        observation_ids(&selected_tracks_amplitude.frames[0]),
        ["obs3"]
    );

    let empty_result = evaluator
        .evaluate(&empty_amplitude_node)
        .expect("filter empty input");
    assert!(empty_result.frames[0].observations.is_empty());

    assert!(loaded
        .session
        .nodes
        .iter()
        .any(|node| node.id == frequency_boundary_node));
    assert!(loaded
        .session
        .selections
        .iter()
        .any(|selection| selection.id.as_str() == "selection_node_amplitude_boundary"));
}

#[test]
fn frozen_track_selection_can_be_filtered_after_save_and_load() {
    let (mut session, assets) = fixture();
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let original = save_and_load(&original_path, &session, &assets);
    let analysis_id = session.analyses[0].id.clone();
    let mut store = original
        .analysis_store(&analysis_id)
        .expect("analysis store");
    let frozen = store
        .freeze_track(
            SelectionId::new("frozen_track").expect("selection ID"),
            "Frozen track observations",
            NodeId::new("node_source").expect("anchor"),
            &TrackId::new("track2").expect("track ID"),
        )
        .expect("freeze track");
    let frozen_node = add_captured_filter(&mut session, frozen, "node_frozen_track");
    let filtered_node = add_filter(
        &mut session,
        "node_frozen_amplitude",
        "Filter frozen observations",
        frozen_node,
        amplitude_threshold(0.5),
    );

    let path = directory.path().join("frozen-filtered.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = Evaluator::new(
        &loaded.session,
        BTreeMap::from([(
            analysis_id.clone(),
            loaded
                .analysis_store(&analysis_id)
                .expect("analysis store after reload"),
        )]),
    )
    .expect("evaluator");
    let result = evaluator
        .evaluate(&filtered_node)
        .expect("filter frozen track");
    assert_eq!(observation_ids(&result.frames[0]), ["obs2"]);
}

#[test]
fn invalid_amplitude_thresholds_are_rejected() {
    for (index, min_amplitude) in [-0.1, f64::NAN, f64::INFINITY].into_iter().enumerate() {
        let (mut session, _) = fixture();
        session.selections.push(Selection {
            id: SelectionId::new(format!("invalid_amplitude_{index}")).expect("selection ID"),
            name: "Invalid amplitude rule".into(),
            anchor_node_id: NodeId::new("node_source").expect("anchor"),
            domain: SelectionDomain::Observations,
            definition: SelectionDefinition::Live {
                rule: amplitude_threshold(min_amplitude),
                extensions: BTreeMap::new(),
            },
            extensions: BTreeMap::new(),
        });
        assert!(session.validate().is_err());
    }
}
