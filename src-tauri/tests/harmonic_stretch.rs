use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::{ComputedObservation, ComputedView, Evaluator};
use spivac::session::{save, LoadedSession, Validate};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

const FUNDAMENTAL_HZ: f64 = 110.0;
const INPUT_FREQUENCIES: [f64; 4] = [110.0, 220.0, 330.0, 440.0];

fn fixture() -> (Session, BTreeMap<String, Vec<u8>>) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    let mut frame: AnalysisFrame = from_str(&chunk).expect("documented frame");
    frame.observations = INPUT_FREQUENCIES
        .iter()
        .enumerate()
        .map(|(index, frequency_hz)| observation(index + 1, *frequency_hz))
        .collect();
    let mut chunk = serde_json::to_vec(&frame).expect("serialize frame");
    chunk.push(b'\n');

    let analysis = &mut session.analyses[0];
    analysis.track_ids.extend(
        (2..=INPUT_FREQUENCIES.len())
            .map(|index| TrackId::new(format!("track{index}")).expect("track ID")),
    );
    analysis.chunks[0].byte_length = chunk.len() as u64;
    analysis.chunks[0].sha256 = hex_digest(&chunk);

    (
        session,
        BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk)]),
    )
}

fn observation(index: usize, frequency_hz: f64) -> Observation {
    Observation {
        id: ObservationId::new(format!("obs{index}")).expect("observation ID"),
        frequency_hz,
        amplitude: index as f64 / 10.0,
        phase_radians: Some(index as f64 / 100.0),
        track_id: Some(TrackId::new(format!("track{index}")).expect("track ID")),
        extensions: BTreeMap::new(),
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn add_harmonic_stretch(
    session: &mut Session,
    id: &str,
    fundamental_hz: f64,
    ratio: f64,
    selection_id: Option<SelectionId>,
) -> NodeId {
    let node_id = NodeId::new(id).expect("harmonic stretch node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").expect("source node")],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::HarmonicStretch {
            fundamental_hz,
            ratio,
            selection_id,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    node_id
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
    let analysis_id = loaded.session.analyses[0].id.clone();
    let stores = BTreeMap::from([(
        analysis_id.clone(),
        loaded.analysis_store(&analysis_id).expect("analysis store"),
    )]);
    Evaluator::new(&loaded.session, stores).expect("evaluator")
}

fn observations(view: &ComputedView) -> Vec<&ComputedObservation> {
    view.frames
        .iter()
        .flat_map(|frame| frame.observations.iter())
        .collect()
}

fn assert_frequencies(view: &ComputedView, expected: &[f64]) {
    let actual = observations(view);
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert!(
            (actual.observation.frequency_hz - expected).abs() <= expected.abs() * 1e-12,
            "expected frequency {expected}, got {}",
            actual.observation.frequency_hz
        );
    }
}

fn assert_non_frequency_fields_preserved(before: &ComputedView, after: &ComputedView) {
    assert_eq!(before.kind, after.kind);
    assert_eq!(before.frames.len(), after.frames.len());
    for (before_frame, after_frame) in before.frames.iter().zip(&after.frames) {
        assert_eq!(before_frame.frame_index, after_frame.frame_index);
        assert_eq!(
            before_frame.timestamp_seconds,
            after_frame.timestamp_seconds
        );
        assert_eq!(
            before_frame.observations.len(),
            after_frame.observations.len()
        );
        for (before_observation, after_observation) in before_frame
            .observations
            .iter()
            .zip(&after_frame.observations)
        {
            assert_eq!(
                before_observation.analysis_id,
                after_observation.analysis_id
            );
            assert_eq!(
                before_observation.observation.id,
                after_observation.observation.id
            );
            assert_eq!(
                before_observation.observation.amplitude,
                after_observation.observation.amplitude
            );
            assert_eq!(
                before_observation.observation.phase_radians,
                after_observation.observation.phase_radians
            );
            assert_eq!(
                before_observation.observation.track_id,
                after_observation.observation.track_id
            );
        }
    }
}

#[test]
fn identity_expansion_and_compression_evaluate_after_save_load() {
    let (mut session, assets) = fixture();
    let identity = add_harmonic_stretch(&mut session, "node_identity", FUNDAMENTAL_HZ, 1.0, None);
    let expansion = add_harmonic_stretch(&mut session, "node_expansion", FUNDAMENTAL_HZ, 2.0, None);
    let compression =
        add_harmonic_stretch(&mut session, "node_compression", FUNDAMENTAL_HZ, 0.5, None);

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("harmonic-stretch.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let source = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("source view");

    let cases = [
        (identity, vec![110.0, 220.0, 330.0, 440.0]),
        (expansion, vec![110.0, 330.0, 550.0, 770.0]),
        (compression, vec![110.0, 165.0, 220.0, 275.0]),
    ];
    for (node_id, expected) in cases {
        let view = evaluator.evaluate(&node_id).expect("evaluate stretch");
        assert_frequencies(&view, &expected);
        assert_non_frequency_fields_preserved(&source, &view);
    }
}

#[test]
fn harmonic_stretch_only_modifies_a_frozen_selection() {
    let (mut session, assets) = fixture();
    let directory = tempfile::tempdir().expect("temporary directory");
    let initial_path = directory.path().join("initial.spivac");
    let initial = save_and_load(&initial_path, &session, &assets);
    let analysis_id = session.analyses[0].id.clone();
    let mut store = initial
        .analysis_store(&analysis_id)
        .expect("analysis store");
    let selection_id = SelectionId::new("frozen_track").expect("selection ID");
    let selection = store
        .freeze_track(
            selection_id.clone(),
            "Frozen track",
            NodeId::new("node_source").expect("source node"),
            &TrackId::new("track2").expect("track ID"),
        )
        .expect("freeze track");
    session.selections.push(selection);
    let node_id = add_harmonic_stretch(
        &mut session,
        "node_frozen_stretch",
        FUNDAMENTAL_HZ,
        2.0,
        Some(selection_id),
    );

    let path = directory.path().join("frozen-harmonic-stretch.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let source = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("source view");
    let stretched = evaluator
        .evaluate(&node_id)
        .expect("evaluate frozen selection");
    assert_frequencies(&stretched, &[110.0, 330.0, 330.0, 440.0]);
    assert_non_frequency_fields_preserved(&source, &stretched);
}

#[test]
fn invalid_harmonic_stretch_parameters_are_rejected() {
    let (session, _) = fixture();
    let invalid_parameters = [
        (0.0, 1.0),
        (-110.0, 1.0),
        (f64::INFINITY, 1.0),
        (f64::NAN, 1.0),
        (110.0, 0.0),
        (110.0, -1.0),
        (110.0, f64::INFINITY),
        (110.0, f64::NAN),
    ];

    for (fundamental_hz, ratio) in invalid_parameters {
        let mut candidate = session.clone();
        add_harmonic_stretch(
            &mut candidate,
            "node_invalid_stretch",
            fundamental_hz,
            ratio,
            None,
        );
        assert!(candidate.validate().is_err());
    }
}

#[test]
fn non_finite_and_non_positive_results_are_rejected() {
    let (mut session, assets) = fixture();
    let non_finite = add_harmonic_stretch(
        &mut session,
        "node_non_finite_result",
        FUNDAMENTAL_HZ,
        f64::MAX,
        None,
    );
    let zero = add_harmonic_stretch(&mut session, "node_zero_result", 220.0, 2.0, None);
    let negative = add_harmonic_stretch(&mut session, "node_negative_result", 330.0, 3.0, None);

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("invalid-harmonic-results.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    assert!(evaluator.evaluate(&non_finite).is_err());
    assert!(evaluator.evaluate(&zero).is_err());
    assert!(evaluator.evaluate(&negative).is_err());
}
