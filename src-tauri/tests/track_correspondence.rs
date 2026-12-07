use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::Evaluator;
use spivac::session::{save, LoadedSession, Validate};
use std::collections::{BTreeMap, BTreeSet};

#[path = "support/session_example.rs"]
mod session_example;

#[derive(Clone)]
struct TrackSeries {
    id: &'static str,
    frequencies_hz: [Option<f64>; 3],
}

struct Fixture {
    _directory: tempfile::TempDir,
    loaded: LoadedSession,
    node_id: NodeId,
    source_analysis_id: AnalysisId,
    target_analysis_id: AnalysisId,
    source_tracks: Vec<TrackSeries>,
    target_tracks: Vec<TrackSeries>,
}

fn fixture(
    source_tracks: Vec<TrackSeries>,
    target_tracks: Vec<TrackSeries>,
    max_mean_frequency_difference_hz: f64,
    max_duration_ratio: f64,
) -> Fixture {
    let (_, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    session.sources[0].duration_samples = 144_000;

    let source_analysis_id = AnalysisId::new("an1").expect("source analysis ID");
    let target_analysis_id = AnalysisId::new("an2").expect("target analysis ID");
    let mut source_analysis = session.analyses[0].clone();
    let mut target_analysis = source_analysis.clone();
    target_analysis.id = target_analysis_id.clone();
    let source_bytes = write_analysis(&mut source_analysis, &source_tracks);
    let target_bytes = write_analysis(&mut target_analysis, &target_tracks);
    session.analyses[0] = source_analysis;
    session.analyses.push(target_analysis);
    session.project_revisions[0]
        .analysis_ids
        .push(target_analysis_id.clone());

    let target_source_node_id = NodeId::new("node_source_b").expect("target source node ID");
    session.nodes.push(TransformationNode {
        id: target_source_node_id.clone(),
        kind_version: 1,
        inputs: Vec::new(),
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Source {
            analysis_id: target_analysis_id.clone(),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });

    let correspondence_node_id =
        NodeId::new("node_correspondence").expect("correspondence node ID");
    session.nodes.push(TransformationNode {
        id: correspondence_node_id.clone(),
        kind_version: 1,
        inputs: vec![
            NodeId::new("node_source").expect("source node ID"),
            target_source_node_id,
        ],
        enabled: true,
        output_kind: MaterialKind::Correspondence,
        operation: Transformation::CreateCorrespondence {
            correspondence_set_id: CorrespondenceSetId::new("correspondence_1")
                .expect("correspondence set ID"),
            max_mean_frequency_difference_hz,
            max_duration_ratio,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });

    let assets = BTreeMap::from([
        (session.analyses[0].chunks[0].path.clone(), source_bytes),
        (session.analyses[1].chunks[0].path.clone(), target_bytes),
    ]);

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("correspondence.spivac");
    save(&path, &session, &assets).expect("save fixture");
    let loaded = LoadedSession::open(path).expect("load fixture");
    Fixture {
        _directory: directory,
        loaded,
        node_id: correspondence_node_id,
        source_analysis_id,
        target_analysis_id,
        source_tracks,
        target_tracks,
    }
}

fn write_analysis(analysis: &mut Analysis, tracks: &[TrackSeries]) -> Vec<u8> {
    analysis.track_ids = tracks
        .iter()
        .map(|track| TrackId::new(track.id).expect("track ID"))
        .collect();
    analysis.frame_count = 3;
    let path = format!("analyses/{}/chunk-0.jsonl", analysis.id);
    let bytes = encode_analysis(analysis, tracks);
    analysis.chunks = vec![ChunkDescriptor {
        path,
        first_frame: 0,
        frame_count: 3,
        byte_length: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        extensions: Extensions::new(),
    }];
    bytes
}

fn encode_analysis(analysis: &Analysis, tracks: &[TrackSeries]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for frame_index in 0..3 {
        let observations = tracks
            .iter()
            .filter_map(|track| {
                track.frequencies_hz[frame_index].map(|frequency_hz| Observation {
                    id: ObservationId::new(format!(
                        "obs_{}_{}_{}",
                        analysis.id, frame_index, track.id
                    ))
                    .expect("observation ID"),
                    frequency_hz,
                    amplitude: 0.5,
                    phase_radians: None,
                    track_id: Some(TrackId::new(track.id).expect("track ID")),
                    extensions: Extensions::new(),
                })
            })
            .collect();
        let frame = AnalysisFrame {
            frame_index: frame_index as u64,
            sample_index: frame_index as u64 * 48_000,
            timestamp_seconds: frame_index as f64,
            observations,
            extensions: Extensions::new(),
        };
        bytes.extend(serde_json::to_vec(&frame).expect("serialize frame"));
        bytes.push(b'\n');
    }
    bytes
}

fn save_analysis_chunks(fixture: &Fixture) -> (Session, BTreeMap<String, Vec<u8>>) {
    let mut session = fixture.loaded.session.clone();
    let source_bytes = write_analysis(&mut session.analyses[0], &fixture.source_tracks);
    let target_bytes = write_analysis(&mut session.analyses[1], &fixture.target_tracks);
    let assets = BTreeMap::from([
        (session.analyses[0].chunks[0].path.clone(), source_bytes),
        (session.analyses[1].chunks[0].path.clone(), target_bytes),
    ]);
    (session, assets)
}

fn evaluator(fixture: &Fixture) -> Evaluator<'_> {
    let mut stores = BTreeMap::new();
    for analysis in &fixture.loaded.session.analyses {
        stores.insert(
            analysis.id.clone(),
            fixture
                .loaded
                .analysis_store(&analysis.id)
                .expect("analysis store"),
        );
    }
    Evaluator::new(&fixture.loaded.session, stores).expect("evaluator")
}

fn series(id: &'static str, frequency_hz: f64) -> TrackSeries {
    TrackSeries {
        id,
        frequencies_hz: [Some(frequency_hz); 3],
    }
}

fn match_pairs(set: &CorrespondenceSet) -> BTreeSet<(String, String)> {
    set.correspondence
        .matches
        .iter()
        .map(|matched| {
            (
                matched.source_track_id.as_str().to_owned(),
                matched.target_track_id.as_str().to_owned(),
            )
        })
        .collect()
}

#[test]
fn identical_analyses_match_deterministically_and_persist() {
    let fixture = fixture(
        vec![series("source_a", 100.0), series("source_b", 500.0)],
        vec![series("target_a", 100.0), series("target_b", 500.0)],
        0.0,
        1.0,
    );
    let analyses_before = fixture.loaded.session.analyses.clone();
    let set = evaluator(&fixture)
        .evaluate_correspondence(&fixture.node_id)
        .expect("evaluate correspondence");
    let repeated = evaluator(&fixture)
        .evaluate_correspondence(&fixture.node_id)
        .expect("repeat correspondence");

    assert_eq!(set, repeated);
    assert_eq!(fixture.loaded.session.analyses, analyses_before);
    assert_eq!(
        set.correspondence.source_analysis_id,
        fixture.source_analysis_id
    );
    assert_eq!(
        set.correspondence.target_analysis_id,
        fixture.target_analysis_id
    );
    assert_eq!(
        match_pairs(&set),
        BTreeSet::from([
            ("source_a".into(), "target_a".into()),
            ("source_b".into(), "target_b".into()),
        ])
    );
    assert!(set
        .correspondence
        .matches
        .iter()
        .all(|matched| matched.confidence_score == 1.0));

    let (mut session, assets) = save_analysis_chunks(&fixture);
    session.correspondence_sets.push(set.clone());
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("saved-correspondence.spivac");
    save(&path, &session, &assets).expect("save correspondence");
    let loaded = LoadedSession::open(path).expect("load correspondence");
    assert_eq!(loaded.session.correspondence_sets, [set]);
    for analysis in &loaded.session.analyses {
        loaded
            .analysis_store(&analysis.id)
            .expect("analysis store")
            .verify_all()
            .expect("verify analysis");
    }
}

#[test]
fn matching_is_one_to_one_and_leaves_tracks_unmatched() {
    let fixture = fixture(
        vec![
            series("source_a", 100.0),
            series("source_b", 100.5),
            series("source_unmatched", 500.0),
        ],
        vec![
            series("target_shared", 101.0),
            series("target_unmatched", 900.0),
        ],
        3.0,
        1.0,
    );
    let set = evaluator(&fixture)
        .evaluate_correspondence(&fixture.node_id)
        .expect("evaluate correspondence");

    assert_eq!(set.correspondence.matches.len(), 1);
    assert_eq!(
        set.correspondence.matches[0].source_track_id.as_str(),
        "source_b"
    );
    assert_eq!(
        set.correspondence.matches[0].target_track_id.as_str(),
        "target_shared"
    );
}

#[test]
fn frequency_and_duration_gates_reject_candidates() {
    let frequency_gate = fixture(
        vec![series("source", 100.0)],
        vec![series("target", 105.0)],
        1.0,
        1.0,
    );
    assert!(evaluator(&frequency_gate)
        .evaluate_correspondence(&frequency_gate.node_id)
        .expect("frequency gate")
        .correspondence
        .matches
        .is_empty());

    let duration_gate = fixture(
        vec![series("source", 100.0)],
        vec![TrackSeries {
            id: "target",
            frequencies_hz: [Some(100.0), None, None],
        }],
        1.0,
        2.0,
    );
    assert!(evaluator(&duration_gate)
        .evaluate_correspondence(&duration_gate.node_id)
        .expect("duration gate")
        .correspondence
        .matches
        .is_empty());
}

#[test]
fn graph_and_persisted_sets_reject_invalid_correspondences() {
    let fixture = fixture(
        vec![series("source", 100.0)],
        vec![series("target", 100.0)],
        1.0,
        1.0,
    );
    let mut session = fixture.loaded.session.clone();
    let set = evaluator(&fixture)
        .evaluate_correspondence(&fixture.node_id)
        .expect("evaluate correspondence");
    let mut duplicate_assignment = set.clone();
    duplicate_assignment
        .correspondence
        .matches
        .push(duplicate_assignment.correspondence.matches[0].clone());
    session.correspondence_sets = vec![duplicate_assignment];
    assert!(session.validate().is_err());

    if let Transformation::CreateCorrespondence {
        max_duration_ratio, ..
    } = &mut session.nodes.last_mut().expect("node").operation
    {
        *max_duration_ratio = 0.5;
    }
    session.correspondence_sets.clear();
    assert!(session.validate().is_err());

    let mut missing_analysis = fixture.loaded.session.clone();
    let target_source_node_id = NodeId::new("node_source_b").expect("source node ID");
    if let Transformation::Source { analysis_id, .. } = &mut missing_analysis
        .nodes
        .iter_mut()
        .find(|node| node.id == target_source_node_id)
        .expect("target source node")
        .operation
    {
        *analysis_id = AnalysisId::new("missing").expect("analysis ID");
    }
    assert!(missing_analysis.validate().is_err());

    let mut self_correspondence = fixture.loaded.session.clone();
    if let Transformation::Source { analysis_id, .. } = &mut self_correspondence
        .nodes
        .iter_mut()
        .find(|node| node.id == target_source_node_id)
        .expect("target source node")
        .operation
    {
        *analysis_id = fixture.source_analysis_id.clone();
    }
    assert!(self_correspondence.validate().is_err());
}
