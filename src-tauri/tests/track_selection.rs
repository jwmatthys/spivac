use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::analysis::AnalysisError;
use spivac::domain::*;
use spivac::evaluation::Evaluator;
use spivac::session::{save, LoadedSession};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

fn fixture() -> (Session, BTreeMap<String, Vec<u8>>) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    let mut frame: AnalysisFrame = from_str(&chunk).expect("documented frame");
    frame.observations.push(Observation {
        id: ObservationId::new("obs2").expect("observation ID"),
        frequency_hz: 880.0,
        amplitude: 0.25,
        phase_radians: None,
        track_id: Some(TrackId::new("track2").expect("track ID")),
        extensions: BTreeMap::new(),
    });
    let mut chunk = serde_json::to_vec(&frame).expect("serialize frame");
    chunk.push(b'\n');

    let analysis = &mut session.analyses[0];
    analysis
        .track_ids
        .push(TrackId::new("track2").expect("track ID"));
    analysis.chunks[0].byte_length = chunk.len() as u64;
    analysis.chunks[0].sha256 = hex_digest(&chunk);

    (
        session,
        BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk)]),
    )
}

fn save_and_load(
    path: &std::path::Path,
    session: &Session,
    assets: &BTreeMap<String, Vec<u8>>,
) -> LoadedSession {
    save(path, session, assets).expect("save session");
    LoadedSession::open(path).expect("load session")
}

fn add_filter_node(session: &mut Session, selection: Selection, node_id: &str) -> NodeId {
    let selection_id = selection.id.clone();
    let input_id = selection.anchor_node_id.clone();
    session.selections.push(selection);
    let node_id = NodeId::new(node_id).expect("filter node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![input_id],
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

fn add_later_track_observation(session: &mut Session, assets: &mut BTreeMap<String, Vec<u8>>) {
    let frame = AnalysisFrame {
        frame_index: 1,
        sample_index: 24_000,
        timestamp_seconds: 0.5,
        observations: vec![Observation {
            id: ObservationId::new("obs3").expect("observation ID"),
            frequency_hz: 445.0,
            amplitude: 0.4,
            phase_radians: None,
            track_id: Some(TrackId::new("track1").expect("track ID")),
            extensions: BTreeMap::new(),
        }],
        extensions: BTreeMap::new(),
    };
    let path = session.analyses[0].chunks[0].path.clone();
    let bytes = assets.get_mut(&path).expect("analysis chunk");
    bytes.extend(serde_json::to_vec(&frame).expect("serialize later frame"));
    bytes.push(b'\n');
    let analysis = &mut session.analyses[0];
    analysis.frame_count = 2;
    analysis.chunks[0].frame_count = 2;
    analysis.chunks[0].byte_length = bytes.len() as u64;
    analysis.chunks[0].sha256 = hex_digest(bytes);
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn evaluator(loaded: &LoadedSession) -> Evaluator<'_> {
    let analysis_id = loaded.session.analyses[0].id.clone();
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("analysis store"),
    )]);
    Evaluator::new(&loaded.session, stores).expect("evaluator")
}

fn ids(frame: &spivac::evaluation::ComputedFrame) -> Vec<String> {
    frame
        .observations
        .iter()
        .map(|observation| observation.observation.id.as_str().to_owned())
        .collect()
}

#[test]
fn track_and_multi_track_selections_filter_graph_observations() {
    let (mut session, assets) = fixture();
    let analysis_id = session.analyses[0].id.clone();
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let original = save_and_load(&original_path, &session, &assets);
    let mut store = original
        .analysis_store(&analysis_id)
        .expect("analysis store");

    let track1 = TrackId::new("track1").expect("track ID");
    let track2 = TrackId::new("track2").expect("track ID");
    let observations = store.track(&track1).expect("track lookup");
    assert_eq!(observations.len(), 1);
    assert_eq!(observations[0].1.id.as_str(), "obs1");

    let single = store
        .select_track(
            SelectionId::new("select_one").expect("selection ID"),
            "One track",
            NodeId::new("node_source").expect("anchor"),
            &track1,
        )
        .expect("select track");
    let combined = store
        .select_tracks(
            SelectionId::new("select_many").expect("selection ID"),
            "Several tracks",
            NodeId::new("node_source").expect("anchor"),
            &[track2.clone(), track1.clone(), track1.clone()],
        )
        .expect("select tracks");
    let empty = store
        .select_tracks(
            SelectionId::new("select_none").expect("selection ID"),
            "No tracks",
            NodeId::new("node_source").expect("anchor"),
            &[],
        )
        .expect("select empty set");
    assert_eq!(
        match &combined.definition {
            SelectionDefinition::Captured { members, .. } => members.len(),
            SelectionDefinition::Live { .. } => panic!("expected captured selection"),
        },
        2
    );

    let single_node = add_filter_node(&mut session, single, "node_select_one");
    let combined_node = add_filter_node(&mut session, combined, "node_select_many");
    let empty_node = add_filter_node(&mut session, empty, "node_select_none");
    let path = directory.path().join("selected.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);

    let single_view = evaluator
        .evaluate(&single_node)
        .expect("evaluate one track");
    assert_eq!(ids(&single_view.frames[0]), ["obs1"]);

    let combined_view = evaluator
        .evaluate(&combined_node)
        .expect("evaluate multiple tracks");
    assert_eq!(ids(&combined_view.frames[0]), ["obs1", "obs2"]);

    let empty_view = evaluator
        .evaluate(&empty_node)
        .expect("evaluate empty selection");
    assert!(empty_view.frames[0].observations.is_empty());
}

#[test]
fn frozen_track_keeps_exact_observations_after_membership_changes_and_reload() {
    let (mut session, mut assets) = fixture();
    let analysis_id = session.analyses[0].id.clone();
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let original = save_and_load(&original_path, &session, &assets);
    let mut store = original
        .analysis_store(&analysis_id)
        .expect("analysis store");
    let track1 = TrackId::new("track1").expect("track ID");
    let live_track = store
        .select_track(
            SelectionId::new("live_track").expect("selection ID"),
            "Track membership",
            NodeId::new("node_source").expect("anchor"),
            &track1,
        )
        .expect("select track");
    let frozen_track = store
        .freeze_track(
            SelectionId::new("frozen_track").expect("selection ID"),
            "Frozen observations",
            NodeId::new("node_source").expect("anchor"),
            &track1,
        )
        .expect("freeze track");
    match &frozen_track.definition {
        SelectionDefinition::Captured { members, .. } => match members.as_slice() {
            [ElementRef::Observation {
                analysis_id: member_analysis_id,
                observation_id,
                ..
            }] => {
                assert_eq!(member_analysis_id, &analysis_id);
                assert_eq!(observation_id.as_str(), "obs1");
            }
            _ => panic!("expected exactly one captured observation"),
        },
        SelectionDefinition::Live { .. } => panic!("expected captured freeze"),
    }

    let live_node = add_filter_node(&mut session, live_track, "node_track_membership");
    let frozen_node = add_filter_node(&mut session, frozen_track.clone(), "node_frozen_track");
    add_later_track_observation(&mut session, &mut assets);

    let path = directory.path().join("frozen.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    assert!(loaded
        .session
        .selections
        .iter()
        .any(|selection| selection == &frozen_track));
    let mut evaluator = evaluator(&loaded);

    let live_view = evaluator
        .evaluate(&live_node)
        .expect("evaluate current track membership");
    assert_eq!(ids(&live_view.frames[0]), ["obs1"]);
    assert_eq!(ids(&live_view.frames[1]), ["obs3"]);

    let frozen_view = evaluator
        .evaluate(&frozen_node)
        .expect("evaluate frozen observations");
    assert_eq!(ids(&frozen_view.frames[0]), ["obs1"]);
    assert!(frozen_view.frames[1].observations.is_empty());
}

#[test]
fn track_selection_operations_report_missing_tracks() {
    let (session, assets) = fixture();
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("session.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let analysis_id = session.analyses[0].id.clone();
    let mut store = loaded.analysis_store(&analysis_id).expect("analysis store");
    let missing = TrackId::new("missing").expect("track ID");

    assert!(matches!(
        store.select_track(
            SelectionId::new("missing_one").expect("selection ID"),
            "Missing",
            NodeId::new("node_source").expect("anchor"),
            &missing,
        ),
        Err(AnalysisError::TrackNotFound(id)) if id == missing
    ));
    assert!(matches!(
        store.select_tracks(
            SelectionId::new("missing_many").expect("selection ID"),
            "Missing",
            NodeId::new("node_source").expect("anchor"),
            std::slice::from_ref(&missing),
        ),
        Err(AnalysisError::TrackNotFound(id)) if id == missing
    ));
    assert!(matches!(
        store.freeze_track(
            SelectionId::new("missing_freeze").expect("selection ID"),
            "Missing",
            NodeId::new("node_source").expect("anchor"),
            &missing,
        ),
        Err(AnalysisError::TrackNotFound(id)) if id == missing
    ));
}
