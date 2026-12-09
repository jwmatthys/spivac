use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::analysis_engine::PersistableAnalysis;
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
    amplitudes: [f64; 3],
}

struct Fixture {
    _directory: tempfile::TempDir,
    loaded: LoadedSession,
    node_id: NodeId,
    region_match_node_id: Option<NodeId>,
    spectral_morph_node_id: Option<NodeId>,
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
        region_match_node_id: None,
        spectral_morph_node_id: None,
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
                    amplitude: track.amplitudes[frame_index],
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

fn fixture_with_region_match(mut fixture: Fixture) -> Fixture {
    let correspondence_set = evaluator(&fixture)
        .evaluate_correspondence(&fixture.node_id)
        .expect("evaluate correspondence");
    let region_match_node_id = NodeId::new("node_region_match").expect("region match node ID");
    let (mut session, assets) = save_analysis_chunks(&fixture);
    session.correspondence_sets.push(correspondence_set);
    session.nodes.push(TransformationNode {
        id: region_match_node_id.clone(),
        kind_version: 1,
        inputs: vec![
            NodeId::new("node_source").expect("source node ID"),
            NodeId::new("node_source_b").expect("target source node ID"),
            fixture.node_id.clone(),
        ],
        enabled: true,
        output_kind: MaterialKind::RegionMatch,
        operation: Transformation::CreateRegionMatch {
            region_match_id: RegionMatchId::new("region_match_1").expect("region match ID"),
            correspondence_set_id: CorrespondenceSetId::new("correspondence_1")
                .expect("correspondence set ID"),
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let path = fixture._directory.path().join("region-match.spivac");
    save(&path, &session, &assets).expect("save region match fixture");
    fixture.loaded = LoadedSession::open(path).expect("load region match fixture");
    fixture.region_match_node_id = Some(region_match_node_id);
    fixture
}

fn fixture_with_spectral_morph(mut fixture: Fixture, morph_amount: f64) -> Fixture {
    fixture = fixture_with_region_match(fixture);
    let region_match_node_id = fixture
        .region_match_node_id
        .as_ref()
        .expect("region match node")
        .clone();
    let region_match = evaluator(&fixture)
        .evaluate_region_match(&region_match_node_id)
        .expect("evaluate region match");
    let (mut session, assets) = save_analysis_chunks(&fixture);
    session.region_matches.push(region_match);
    let spectral_morph_node_id =
        NodeId::new("node_spectral_morph").expect("spectral morph node ID");
    session.nodes.push(TransformationNode {
        id: spectral_morph_node_id.clone(),
        kind_version: 1,
        inputs: vec![
            NodeId::new("node_source").expect("source node ID"),
            NodeId::new("node_source_b").expect("target source node ID"),
            region_match_node_id,
        ],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::CreateSpectralMorph {
            region_match_id: RegionMatchId::new("region_match_1").expect("region match ID"),
            morph_amount,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let path = fixture._directory.path().join("spectral-morph.spivac");
    save(&path, &session, &assets).expect("save spectral morph fixture");
    fixture.loaded = LoadedSession::open(path).expect("load spectral morph fixture");
    fixture.spectral_morph_node_id = Some(spectral_morph_node_id);
    fixture
}

fn save_morphed_analysis(
    fixture: &Fixture,
    morphed: PersistableAnalysis,
    filename: &str,
) -> (LoadedSession, NodeId) {
    let (mut session, mut assets) = save_analysis_chunks(fixture);
    let analysis_id = morphed.analysis.id.clone();
    assets.extend(morphed.assets);
    session.analyses.push(morphed.analysis);
    session.project_revisions[0]
        .analysis_ids
        .push(analysis_id.clone());
    let source_node_id = NodeId::new("node_morphed_source").expect("morphed source node ID");
    session.nodes.push(TransformationNode {
        id: source_node_id.clone(),
        kind_version: 1,
        inputs: Vec::new(),
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::Source {
            analysis_id,
            extensions: Extensions::new(),
        },
        extensions: Extensions::new(),
    });
    let path = fixture._directory.path().join(filename);
    save(&path, &session, &assets).expect("save morphed analysis");
    (
        LoadedSession::open(path).expect("load morphed analysis"),
        source_node_id,
    )
}

fn series(id: &'static str, frequency_hz: f64) -> TrackSeries {
    TrackSeries {
        id,
        frequencies_hz: [Some(frequency_hz); 3],
        amplitudes: [0.5; 3],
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
            amplitudes: [0.5; 3],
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

#[test]
fn identical_region_match_is_deterministic_and_persists_with_its_set() {
    let fixture = fixture_with_region_match(fixture(
        vec![series("source_a", 100.0), series("source_b", 500.0)],
        vec![series("target_a", 100.0), series("target_b", 500.0)],
        0.0,
        1.0,
    ));
    let node_id = fixture
        .region_match_node_id
        .as_ref()
        .expect("region match node");
    let correspondence_set = &fixture.loaded.session.correspondence_sets[0];
    let mut evaluator = evaluator(&fixture);
    let region_match = evaluator
        .evaluate_region_match(node_id)
        .expect("evaluate region match");
    let repeated = evaluator
        .evaluate_region_match(node_id)
        .expect("repeat region match");

    assert_eq!(region_match, repeated);
    assert_eq!(region_match.correspondence_set_id, correspondence_set.id);
    assert_eq!(region_match.matched_track_count, 2);
    assert_eq!(region_match.unmatched_source_track_count, 0);
    assert_eq!(region_match.unmatched_target_track_count, 0);
    assert_eq!(
        region_match.statistics.average_frequency_difference_hz,
        Some(0.0)
    );
    assert_eq!(region_match.statistics.average_duration_ratio, Some(1.0));
    assert_eq!(region_match.statistics.matched_duration_seconds, 4.0);
    assert_eq!(region_match.statistics.matched_observation_count, 12);
    assert!(matches!(
        evaluator.evaluate(node_id),
        Err(spivac::evaluation::EvaluationError::Invalid(_))
    ));

    let (mut session, assets) = save_analysis_chunks(&fixture);
    session.region_matches.push(region_match.clone());
    let path = fixture._directory.path().join("saved-region-match.spivac");
    save(&path, &session, &assets).expect("save region match");
    let loaded = LoadedSession::open(path).expect("reload region match");
    assert_eq!(loaded.session.region_matches, [region_match]);
    assert_eq!(
        loaded.session.correspondence_sets,
        fixture.loaded.session.correspondence_sets
    );
    for analysis in &loaded.session.analyses {
        loaded
            .analysis_store(&analysis.id)
            .expect("analysis store")
            .verify_all()
            .expect("verify analysis");
    }
}

#[test]
fn partial_region_match_reports_unmatched_tracks_and_quality_metrics() {
    let fixture = fixture_with_region_match(fixture(
        vec![
            series("source_matched", 100.0),
            series("source_unmatched", 900.0),
        ],
        vec![
            TrackSeries {
                id: "target_matched",
                frequencies_hz: [Some(102.0), Some(102.0), None],
                amplitudes: [0.5; 3],
            },
            series("target_unmatched", 1200.0),
        ],
        3.0,
        2.0,
    ));
    let node_id = fixture
        .region_match_node_id
        .as_ref()
        .expect("region match node");
    let region_match = evaluator(&fixture)
        .evaluate_region_match(node_id)
        .expect("evaluate partial region match");

    assert_eq!(region_match.matched_track_count, 1);
    assert_eq!(region_match.unmatched_source_track_count, 1);
    assert_eq!(region_match.unmatched_target_track_count, 1);
    assert_eq!(
        region_match.statistics.average_frequency_difference_hz,
        Some(2.0)
    );
    assert_eq!(region_match.statistics.average_duration_ratio, Some(2.0));
    assert_eq!(region_match.statistics.matched_duration_seconds, 1.0);
    assert_eq!(region_match.statistics.matched_observation_count, 5);
}

#[test]
fn empty_region_matches_allow_each_side_to_be_unmatched() {
    for (source_tracks, target_tracks, expected_source_unmatched, expected_target_unmatched) in [
        (vec![], vec![series("target", 100.0)], 0, 1),
        (vec![series("source", 100.0)], vec![], 1, 0),
        (
            vec![series("source", 100.0)],
            vec![series("target", 1000.0)],
            1,
            1,
        ),
        (vec![], vec![], 0, 0),
    ] {
        let fixture = fixture_with_region_match(fixture(source_tracks, target_tracks, 1.0, 1.0));
        let node_id = fixture
            .region_match_node_id
            .as_ref()
            .expect("region match node");
        let region_match = evaluator(&fixture)
            .evaluate_region_match(node_id)
            .expect("evaluate empty-side region match");

        assert_eq!(region_match.matched_track_count, 0);
        assert_eq!(
            region_match.unmatched_source_track_count,
            expected_source_unmatched
        );
        assert_eq!(
            region_match.unmatched_target_track_count,
            expected_target_unmatched
        );
        assert_eq!(
            region_match.statistics.average_frequency_difference_hz,
            None
        );
        assert_eq!(region_match.statistics.average_duration_ratio, None);
        assert_eq!(region_match.statistics.matched_duration_seconds, 0.0);
        assert_eq!(region_match.statistics.matched_observation_count, 0);
    }
}

#[test]
fn region_match_rejects_missing_or_inconsistent_relationship_data() {
    let fixture = fixture_with_region_match(fixture(
        vec![series("source", 100.0)],
        vec![series("target", 100.0)],
        1.0,
        1.0,
    ));
    let mut missing_set = fixture.loaded.session.clone();
    missing_set.correspondence_sets.clear();
    assert!(missing_set.validate().is_err());

    let mut mismatched_analyses = fixture.loaded.session.clone();
    mismatched_analyses.correspondence_sets[0]
        .correspondence
        .source_analysis_id = fixture.target_analysis_id.clone();
    assert!(mismatched_analyses.validate().is_err());

    let mut mismatched_graph_inputs = fixture.loaded.session.clone();
    let target_source_node_id = NodeId::new("node_source_b").expect("target source node ID");
    let region_match_node_id = fixture
        .region_match_node_id
        .as_ref()
        .expect("region match node");
    mismatched_graph_inputs
        .nodes
        .iter_mut()
        .find(|node| &node.id == region_match_node_id)
        .expect("region match node")
        .inputs[0] = target_source_node_id.clone();
    assert!(mismatched_graph_inputs.validate().is_err());

    let mut missing_analysis = fixture.loaded.session.clone();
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

    let region_match = evaluator(&fixture)
        .evaluate_region_match(
            fixture
                .region_match_node_id
                .as_ref()
                .expect("region match node"),
        )
        .expect("evaluate region match");
    let mut duplicate_track_ref = region_match;
    duplicate_track_ref
        .track_correspondences
        .push(duplicate_track_ref.track_correspondences[0].clone());
    duplicate_track_ref.matched_track_count += 1;
    duplicate_track_ref.unmatched_source_track_count = 0;
    duplicate_track_ref.unmatched_target_track_count = 0;
    let mut invalid_region_match = fixture.loaded.session.clone();
    invalid_region_match
        .region_matches
        .push(duplicate_track_ref);
    assert!(invalid_region_match.validate().is_err());

    assert!(RegionMatchId::new("invalid id").is_err());
}

#[test]
fn spectral_morph_interpolates_matched_tracks_and_fades_unmatched_tracks() {
    let source_tracks = vec![
        TrackSeries {
            id: "source_matched",
            frequencies_hz: [Some(100.0), None, Some(200.0)],
            amplitudes: [0.2; 3],
        },
        series("source_unmatched", 900.0),
    ];
    let target_tracks = vec![
        TrackSeries {
            id: "target_matched",
            frequencies_hz: [Some(300.0); 3],
            amplitudes: [0.8; 3],
        },
        series("target_unmatched", 1_200.0),
    ];
    let midpoint_fixture = fixture_with_spectral_morph(
        fixture(source_tracks.clone(), target_tracks.clone(), 250.0, 1.0),
        0.5,
    );
    let morph_node_id = midpoint_fixture
        .spectral_morph_node_id
        .as_ref()
        .expect("spectral morph node");
    let mut morph_evaluator = evaluator(&midpoint_fixture);
    let midpoint = morph_evaluator
        .create_spectral_morph(
            morph_node_id,
            AnalysisId::new("an_morph_mid").expect("output analysis ID"),
        )
        .expect("create midpoint morph");
    let repeated = evaluator(&midpoint_fixture)
        .create_spectral_morph(
            morph_node_id,
            AnalysisId::new("an_morph_mid").expect("output analysis ID"),
        )
        .expect("repeat midpoint morph");
    assert_eq!(midpoint, repeated);
    assert_eq!(midpoint.analysis.backend.id, "spivac.spectral_morph");
    assert_eq!(midpoint.analysis.frame_count, 3);
    assert_eq!(
        midpoint
            .analysis
            .parameters
            .get("spectral_morph")
            .and_then(|value| value["observation_alignment"].as_str()),
        Some("normalized_track_position_linear_resampling")
    );

    let (midpoint_loaded, midpoint_source) = save_morphed_analysis(
        &midpoint_fixture,
        midpoint.clone(),
        "morphed-midpoint.spivac",
    );
    let mut morph_store = midpoint_loaded
        .analysis_store(&midpoint.analysis.id)
        .expect("morphed analysis store");
    morph_store.verify_all().expect("verify morphed analysis");
    let midpoint_frames = (0..midpoint.analysis.frame_count)
        .map(|index| morph_store.frame(index).expect("morphed frame"))
        .collect::<Vec<_>>();
    for (frame, expected_frequency) in midpoint_frames.iter().zip([200.0, 225.0, 250.0]) {
        let mut values = frame
            .observations
            .iter()
            .map(|observation| (observation.frequency_hz, observation.amplitude))
            .collect::<Vec<_>>();
        values.sort_by(|left, right| left.0.total_cmp(&right.0));
        assert_eq!(
            values,
            [(expected_frequency, 0.5), (900.0, 0.25), (1_200.0, 0.25)]
        );
    }
    let input_track_ids: BTreeSet<_> = source_tracks
        .iter()
        .chain(&target_tracks)
        .map(|track| TrackId::new(track.id).expect("input track ID"))
        .collect();
    assert!(midpoint
        .analysis
        .track_ids
        .iter()
        .all(|track_id| !input_track_ids.contains(track_id)));
    let input_observation_ids: BTreeSet<_> = [
        ("an1", source_tracks.as_slice()),
        ("an2", target_tracks.as_slice()),
    ]
    .into_iter()
    .flat_map(|(analysis_id, tracks)| {
        tracks.iter().flat_map(move |track| {
            track
                .frequencies_hz
                .iter()
                .enumerate()
                .filter(|(_, frequency)| frequency.is_some())
                .map(move |(frame_index, _)| {
                    ObservationId::new(format!("obs_{}_{}_{}", analysis_id, frame_index, track.id))
                        .expect("input observation ID")
                })
        })
    })
    .collect();
    assert!(midpoint_frames
        .iter()
        .flat_map(|frame| &frame.observations)
        .all(|observation| !input_observation_ids.contains(&observation.id)));
    let mut stores = BTreeMap::new();
    for analysis in &midpoint_loaded.session.analyses {
        stores.insert(
            analysis.id.clone(),
            midpoint_loaded
                .analysis_store(&analysis.id)
                .expect("analysis store"),
        );
    }
    let evaluated = Evaluator::new(&midpoint_loaded.session, stores)
        .expect("morphed session evaluator")
        .evaluate(&midpoint_source)
        .expect("evaluate persisted morph");
    let morph_audio =
        spivac::rendering::render_material(&evaluated, evaluated.frames[0].timestamp_seconds)
            .expect("render persisted morph");
    assert!(morph_audio.samples.iter().any(|sample| sample.abs() > 0.01));
    assert_eq!(
        evaluated
            .frames
            .iter()
            .map(|frame| frame
                .observations
                .iter()
                .map(|observation| observation.observation.frequency_hz)
                .collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [
            vec![200.0, 900.0, 1_200.0],
            vec![225.0, 900.0, 1_200.0],
            vec![250.0, 900.0, 1_200.0]
        ]
    );

    for (morph_amount, mut expected_values) in [
        (
            0.0,
            vec![
                (100.0, 0.2),
                (200.0, 0.2),
                (900.0, 0.5),
                (900.0, 0.5),
                (900.0, 0.5),
            ],
        ),
        (
            1.0,
            vec![
                (300.0, 0.8),
                (300.0, 0.8),
                (300.0, 0.8),
                (1_200.0, 0.5),
                (1_200.0, 0.5),
                (1_200.0, 0.5),
            ],
        ),
    ] {
        let endpoint_fixture = fixture_with_spectral_morph(
            fixture(source_tracks.clone(), target_tracks.clone(), 250.0, 1.0),
            morph_amount,
        );
        let endpoint_node_id = endpoint_fixture
            .spectral_morph_node_id
            .as_ref()
            .expect("spectral morph node");
        let endpoint = evaluator(&endpoint_fixture)
            .create_spectral_morph(
                endpoint_node_id,
                AnalysisId::new(if morph_amount == 0.0 {
                    "an_morph_start"
                } else {
                    "an_morph_end"
                })
                .expect("output analysis ID"),
            )
            .expect("create endpoint morph");
        let endpoint_analysis_id = endpoint.analysis.id.clone();
        let endpoint_frame_count = endpoint.analysis.frame_count;
        assert_eq!(endpoint_frame_count, 3);
        assert_eq!(
            endpoint.analysis.track_ids.len(),
            if morph_amount == 0.0 {
                source_tracks.len()
            } else {
                target_tracks.len()
            }
        );
        let loaded = save_morphed_analysis(
            &endpoint_fixture,
            endpoint,
            if morph_amount == 0.0 {
                "morphed-start.spivac"
            } else {
                "morphed-end.spivac"
            },
        )
        .0;
        let mut analysis_store = loaded
            .analysis_store(&endpoint_analysis_id)
            .expect("endpoint analysis store");
        analysis_store.verify_all().expect("verify endpoint output");
        let mut actual = (0..endpoint_frame_count)
            .flat_map(|index| {
                analysis_store
                    .frame(index)
                    .expect("endpoint frame")
                    .observations
            })
            .map(|observation| (observation.frequency_hz, observation.amplitude))
            .collect::<Vec<_>>();
        let sort_values = |values: &mut Vec<(f64, f64)>| {
            values.sort_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then_with(|| left.1.total_cmp(&right.1))
            });
        };
        sort_values(&mut actual);
        sort_values(&mut expected_values);
        assert_eq!(actual, expected_values);
    }

    let empty_fixture = fixture_with_spectral_morph(fixture(vec![], vec![], 0.0, 1.0), 0.5);
    let empty_node = empty_fixture
        .spectral_morph_node_id
        .as_ref()
        .expect("spectral morph node");
    let empty = evaluator(&empty_fixture)
        .create_spectral_morph(
            empty_node,
            AnalysisId::new("an_morph_empty").expect("output analysis ID"),
        )
        .expect("create empty morph");
    assert!(empty.analysis.track_ids.is_empty());
    assert_eq!(empty.analysis.frame_count, 3);
    assert!(empty.analysis.chunks[0].frame_count == 3);

    for (source_tracks, target_tracks, expected_frequency) in [
        (vec![], vec![series("target_only", 600.0)], 600.0),
        (vec![series("source_only", 400.0)], vec![], 400.0),
    ] {
        let one_sided =
            fixture_with_spectral_morph(fixture(source_tracks, target_tracks, 0.0, 1.0), 0.5);
        let node_id = one_sided
            .spectral_morph_node_id
            .as_ref()
            .expect("spectral morph node");
        let output = evaluator(&one_sided)
            .create_spectral_morph(
                node_id,
                AnalysisId::new("an_morph_one_sided").expect("output analysis ID"),
            )
            .expect("create one-sided morph");
        let output_bytes = output.assets.values().next().expect("morph chunk").clone();
        let frame_bytes = output_bytes
            .split(|byte| *byte == b'\n')
            .next()
            .expect("first analysis frame");
        let output_frame: AnalysisFrame =
            from_str(std::str::from_utf8(frame_bytes).expect("analysis JSONL"))
                .expect("analysis frame");
        assert_eq!(output_frame.observations.len(), 1);
        assert_eq!(
            output_frame.observations[0].frequency_hz,
            expected_frequency
        );
        assert_eq!(output_frame.observations[0].amplitude, 0.25);
    }
}

#[test]
fn spectral_morph_rejects_invalid_amounts_and_mismatched_region_inputs() {
    let fixture = fixture_with_spectral_morph(
        fixture(
            vec![series("source", 100.0)],
            vec![series("target", 100.0)],
            1.0,
            1.0,
        ),
        0.5,
    );
    let mut invalid_amount = fixture.loaded.session.clone();
    if let Transformation::CreateSpectralMorph { morph_amount, .. } = &mut invalid_amount
        .nodes
        .last_mut()
        .expect("morph node")
        .operation
    {
        *morph_amount = f64::NAN;
    }
    assert!(invalid_amount.validate().is_err());

    let mut swapped_analyses = fixture.loaded.session.clone();
    let source_node_id = NodeId::new("node_source").expect("source node ID");
    let target_node_id = NodeId::new("node_source_b").expect("target source node ID");
    let morph_node = swapped_analyses
        .nodes
        .iter_mut()
        .find(|node| matches!(node.operation, Transformation::CreateSpectralMorph { .. }))
        .expect("morph node");
    morph_node.inputs[0] = target_node_id;
    morph_node.inputs[1] = source_node_id;
    assert!(swapped_analyses.validate().is_err());

    let mut missing_region_match = fixture.loaded.session.clone();
    missing_region_match.region_matches.clear();
    assert!(missing_region_match.validate().is_err());
}
