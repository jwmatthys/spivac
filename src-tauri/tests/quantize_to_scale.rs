use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::{ComputedObservation, ComputedView, Evaluator};
use spivac::session::{save, LoadedSession, Validate};
use std::collections::BTreeMap;

#[path = "support/session_example.rs"]
mod session_example;

const ROOT_FREQUENCY_HZ: f64 = 440.0;
const INPUT_CENTS: [f64; 14] = [
    0.0, 110.0, 210.0, 310.0, 410.0, 175.0, 100.0, 200.0, 300.0, 400.0, 500.0, 150.0, 60.0, 50.0,
];

fn fixture() -> (Session, BTreeMap<String, Vec<u8>>) {
    let (chunk, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    let mut session: Session = from_str(&manifest).expect("documented session");
    let mut frame: AnalysisFrame = from_str(&chunk).expect("documented frame");
    frame.observations = INPUT_CENTS
        .iter()
        .enumerate()
        .map(|(index, cents)| observation(index + 1, frequency_for_cents(*cents)))
        .collect();
    let mut chunk = serde_json::to_vec(&frame).expect("serialize frame");
    chunk.push(b'\n');

    let analysis = &mut session.analyses[0];
    analysis.track_ids.extend(
        (2..=INPUT_CENTS.len())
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

fn frequency_for_cents(cents: f64) -> f64 {
    ROOT_FREQUENCY_HZ * 2.0_f64.powf(cents / 1200.0)
}

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn add_quantize_node(
    session: &mut Session,
    id: &str,
    scale: QuantizationScale,
    tolerance_cents: f64,
    selection_id: Option<SelectionId>,
) -> NodeId {
    let node_id = NodeId::new(id).expect("quantize node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![NodeId::new("node_source").expect("source node")],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::QuantizeToScale {
            root_frequency_hz: ROOT_FREQUENCY_HZ,
            scale,
            tolerance_cents,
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

fn assert_frequency(view: &ComputedView, index: usize, expected: f64) {
    let actual = observations(view)[index].observation.frequency_hz;
    assert!(
        (actual - expected).abs() <= expected.abs() * 1e-11,
        "frequency mismatch at observation {index}: expected {expected}, got {actual}"
    );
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
fn builtin_scales_snap_near_degrees_and_leave_out_of_tolerance_values_unchanged() {
    let (mut session, assets) = fixture();
    let cases = [
        (QuantizationScale::Chromatic12Tet, 1, 100.0, 6),
        (QuantizationScale::Chromatic24Tet, 12, 50.0, 13),
        (QuantizationScale::Major, 2, 200.0, 7),
        (QuantizationScale::NaturalMinor, 3, 300.0, 8),
        (QuantizationScale::PentatonicMajor, 4, 400.0, 9),
        (QuantizationScale::PentatonicMinor, 3, 300.0, 8),
    ];
    let mut nodes = Vec::new();
    for (index, (scale, _, _, _)) in cases.iter().enumerate() {
        nodes.push(add_quantize_node(
            &mut session,
            &format!("node_quantize_{index}"),
            *scale,
            15.0,
            None,
        ));
    }
    let zero_tolerance_node = add_quantize_node(
        &mut session,
        "node_zero_tolerance",
        QuantizationScale::Major,
        0.0,
        None,
    );
    let tie_node = add_quantize_node(
        &mut session,
        "node_tie",
        QuantizationScale::Chromatic12Tet,
        50.0,
        None,
    );

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("quantized.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let source = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("source view");

    for ((_, near_index, target_cents, exact_index), node_id) in cases.iter().zip(&nodes) {
        let view = evaluator.evaluate(node_id).expect("evaluate scale");
        assert_frequency(&view, *near_index, frequency_for_cents(*target_cents));
        assert_frequency(&view, 5, frequency_for_cents(INPUT_CENTS[5]));
        assert_frequency(
            &view,
            *exact_index,
            frequency_for_cents(INPUT_CENTS[*exact_index]),
        );
        assert_non_frequency_fields_preserved(&source, &view);
    }

    let zero_tolerance = evaluator
        .evaluate(&zero_tolerance_node)
        .expect("evaluate zero tolerance");
    assert_frequency(&zero_tolerance, 0, ROOT_FREQUENCY_HZ);

    let tie = evaluator.evaluate(&tie_node).expect("evaluate tie");
    assert_frequency(&tie, 11, frequency_for_cents(100.0));
}

#[test]
fn quantization_is_scoped_to_frozen_selection_and_survives_save_load() {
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
    let node_id = add_quantize_node(
        &mut session,
        "node_frozen_quantize",
        QuantizationScale::Chromatic12Tet,
        15.0,
        Some(selection_id),
    );

    let path = directory.path().join("frozen-quantization.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let source = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("source view");
    let quantized = evaluator
        .evaluate(&node_id)
        .expect("evaluate selected quantization");

    assert_frequency(&quantized, 1, frequency_for_cents(100.0));
    for (index, cents) in INPUT_CENTS.iter().enumerate() {
        if index != 1 {
            assert_frequency(&quantized, index, frequency_for_cents(*cents));
        }
    }
    assert_non_frequency_fields_preserved(&source, &quantized);
}

#[test]
fn invalid_scale_quantization_parameters_are_rejected() {
    let (session, _) = fixture();
    let invalid_parameters = [
        (0.0, 15.0),
        (-440.0, 15.0),
        (f64::INFINITY, 15.0),
        (f64::NAN, 15.0),
        (440.0, -1.0),
        (440.0, f64::INFINITY),
        (440.0, f64::NAN),
    ];

    for (root_frequency_hz, tolerance_cents) in invalid_parameters {
        let mut candidate = session.clone();
        let node_id = NodeId::new("node_invalid_quantize").expect("node ID");
        candidate.nodes.push(TransformationNode {
            id: node_id,
            kind_version: 1,
            inputs: vec![NodeId::new("node_source").expect("source node")],
            enabled: true,
            output_kind: MaterialKind::Temporal,
            operation: Transformation::QuantizeToScale {
                root_frequency_hz,
                scale: QuantizationScale::Major,
                tolerance_cents,
                selection_id: None,
                extensions: BTreeMap::new(),
            },
            extensions: BTreeMap::new(),
        });
        assert!(candidate.validate().is_err());
    }
}
