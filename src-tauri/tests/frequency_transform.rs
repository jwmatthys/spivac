use serde_json::from_str;
use sha2::{Digest, Sha256};
use spivac::domain::*;
use spivac::evaluation::{ComputedObservation, ComputedView, Evaluator};
use spivac::session::{save, LoadedSession, Validate};
use std::collections::BTreeMap;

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

fn hex_digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn add_transform(
    session: &mut Session,
    id: &str,
    input_node_id: NodeId,
    mode: FrequencyTransformMode,
    selection_id: Option<SelectionId>,
) -> NodeId {
    let node_id = NodeId::new(id).expect("transform node ID");
    session.nodes.push(TransformationNode {
        id: node_id.clone(),
        kind_version: 1,
        inputs: vec![input_node_id],
        enabled: true,
        output_kind: MaterialKind::Temporal,
        operation: Transformation::FrequencyTransform {
            mode,
            selection_id,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    });
    node_id
}

fn add_filter(
    session: &mut Session,
    selection: Selection,
    node_id: &str,
    input_node_id: NodeId,
) -> NodeId {
    let node_id = NodeId::new(node_id).expect("filter node ID");
    let selection_id = selection.id.clone();
    session.selections.push(selection);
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

fn live_frequency_selection(
    id: &str,
    anchor_node_id: NodeId,
    min_hz: f64,
    max_hz: f64,
) -> Selection {
    Selection {
        id: SelectionId::new(id).expect("selection ID"),
        name: "Frequency range".into(),
        anchor_node_id,
        domain: SelectionDomain::Observations,
        definition: SelectionDefinition::Live {
            rule: SelectionRule::FrequencyRange {
                version: 1,
                min_hz,
                max_hz,
                extensions: BTreeMap::new(),
            },
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    }
}

fn observations(view: &ComputedView) -> Vec<&ComputedObservation> {
    view.frames
        .iter()
        .flat_map(|frame| frame.observations.iter())
        .collect()
}

fn frequencies(view: &ComputedView) -> Vec<f64> {
    observations(view)
        .into_iter()
        .map(|observation| observation.observation.frequency_hz)
        .collect()
}

fn assert_frequencies(view: &ComputedView, expected: &[f64]) {
    let actual = frequencies(view);
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert!((actual - expected).abs() <= expected.abs().max(1e-300) * 1e-12);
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

#[test]
fn all_frequency_transform_modes_evaluate_after_save_and_load() {
    let (mut session, assets) = fixture();
    let source_node = NodeId::new("node_source").expect("source node");
    let additive_positive = add_transform(
        &mut session,
        "node_add_positive",
        source_node.clone(),
        FrequencyTransformMode::Additive { delta_hz: 100.0 },
        None,
    );
    let additive_negative = add_transform(
        &mut session,
        "node_add_negative",
        source_node.clone(),
        FrequencyTransformMode::Additive { delta_hz: -100.0 },
        None,
    );
    let multiplicative_octave = add_transform(
        &mut session,
        "node_multiply_octave",
        source_node.clone(),
        FrequencyTransformMode::Multiplicative { ratio: 2.0 },
        None,
    );
    let multiplicative_compression = add_transform(
        &mut session,
        "node_multiply_compression",
        source_node.clone(),
        FrequencyTransformMode::Multiplicative { ratio: 0.5 },
        None,
    );
    let pivoted_multiplication = add_transform(
        &mut session,
        "node_multiply_pivot",
        source_node.clone(),
        FrequencyTransformMode::MultiplicativeAroundPivot {
            ratio: 0.5,
            pivot_hz: 440.0,
        },
        None,
    );
    let exponential_identity = add_transform(
        &mut session,
        "node_exponential_identity",
        source_node.clone(),
        FrequencyTransformMode::Exponential {
            exponent: 1.0,
            pivot_hz: 440.0,
        },
        None,
    );
    let zero_pivot_exponential = add_transform(
        &mut session,
        "node_exponential_zero_pivot",
        source_node.clone(),
        FrequencyTransformMode::Exponential {
            exponent: 2.0,
            pivot_hz: 0.0,
        },
        None,
    );
    let exponential_compression = add_transform(
        &mut session,
        "node_exponential_compression",
        source_node.clone(),
        FrequencyTransformMode::Exponential {
            exponent: 0.5,
            pivot_hz: 440.0,
        },
        None,
    );
    let exponential_expansion = add_transform(
        &mut session,
        "node_exponential_expansion",
        source_node.clone(),
        FrequencyTransformMode::Exponential {
            exponent: 2.0,
            pivot_hz: 440.0,
        },
        None,
    );
    let exponential_extreme_ratio = add_transform(
        &mut session,
        "node_exponential_extreme_ratio",
        source_node.clone(),
        FrequencyTransformMode::Exponential {
            exponent: 0.5,
            pivot_hz: 1e-300,
        },
        None,
    );
    let inversion = add_transform(
        &mut session,
        "node_inversion",
        source_node,
        FrequencyTransformMode::Invert { pivot_hz: 440.0 },
        None,
    );
    let inversion_twice = add_transform(
        &mut session,
        "node_inversion_twice",
        inversion.clone(),
        FrequencyTransformMode::Invert { pivot_hz: 440.0 },
        None,
    );

    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("frequency-transforms.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let source = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("source view");

    let cases = [
        (additive_positive, vec![320.0, 540.0, 980.0, 1_860.0]),
        (additive_negative, vec![120.0, 340.0, 780.0, 1_660.0]),
        (multiplicative_octave, vec![440.0, 880.0, 1_760.0, 3_520.0]),
        (multiplicative_compression, vec![110.0, 220.0, 440.0, 880.0]),
        (pivoted_multiplication, vec![330.0, 440.0, 660.0, 1_100.0]),
        (exponential_identity, vec![220.0, 440.0, 880.0, 1_760.0]),
        (
            zero_pivot_exponential,
            vec![48_400.0, 193_600.0, 774_400.0, 3_097_600.0],
        ),
        (
            exponential_compression,
            [220.0_f64, 440.0, 880.0, 1_760.0]
                .map(|frequency| 440.0 * (frequency / 440.0).powf(0.5))
                .to_vec(),
        ),
        (
            exponential_expansion,
            [220.0_f64, 440.0, 880.0, 1_760.0]
                .map(|frequency| 440.0 * (frequency / 440.0).powf(2.0))
                .to_vec(),
        ),
        (
            exponential_extreme_ratio,
            [220.0_f64, 440.0, 880.0, 1_760.0]
                .map(|frequency| (1e-300 * frequency).sqrt())
                .to_vec(),
        ),
        (inversion, vec![880.0, 440.0, 220.0, 110.0]),
    ];
    for (node_id, expected) in cases {
        let view = evaluator.evaluate(&node_id).expect("evaluate transform");
        assert_frequencies(&view, &expected);
        assert_non_frequency_fields_preserved(&source, &view);
    }

    let twice = evaluator
        .evaluate(&inversion_twice)
        .expect("apply inversion twice");
    assert_frequencies(&twice, &[220.0, 440.0, 880.0, 1_760.0]);
    assert_non_frequency_fields_preserved(&source, &twice);
}

#[test]
fn frequency_transform_chains_with_track_selection_filtering_and_freezing() {
    let (mut session, assets) = fixture();
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let original = save_and_load(&original_path, &session, &assets);
    let analysis_id = session.analyses[0].id.clone();
    let mut store = original
        .analysis_store(&analysis_id)
        .expect("analysis store");
    let source_node = NodeId::new("node_source").expect("source node");

    let selected_track_id = SelectionId::new("selected_tracks").expect("selection ID");
    let selected_tracks = store
        .select_tracks(
            selected_track_id.clone(),
            "Selected tracks",
            source_node.clone(),
            &[
                TrackId::new("track2").expect("track ID"),
                TrackId::new("track3").expect("track ID"),
            ],
        )
        .expect("select tracks");
    let track_filter = add_filter(
        &mut session,
        selected_tracks,
        "node_track_filter",
        source_node.clone(),
    );
    let range_selection =
        live_frequency_selection("track_frequency_range", track_filter.clone(), 400.0, 900.0);
    let range_filter = add_filter(
        &mut session,
        range_selection,
        "node_track_range_filter",
        track_filter,
    );
    let selected_transform = add_transform(
        &mut session,
        "node_selected_transform",
        range_filter,
        FrequencyTransformMode::Additive { delta_hz: 10.0 },
        Some(selected_track_id),
    );

    let frozen_track_id = SelectionId::new("frozen_track").expect("selection ID");
    let frozen_track = store
        .freeze_track(
            frozen_track_id.clone(),
            "Frozen track",
            source_node.clone(),
            &TrackId::new("track2").expect("track ID"),
        )
        .expect("freeze track");
    let frozen_filter = add_filter(
        &mut session,
        frozen_track,
        "node_frozen_filter",
        source_node,
    );
    let frozen_transform = add_transform(
        &mut session,
        "node_frozen_transform",
        frozen_filter,
        FrequencyTransformMode::Multiplicative { ratio: 2.0 },
        Some(frozen_track_id),
    );

    let path = directory.path().join("chained-transforms.spivac");
    let loaded = save_and_load(&path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    let selected = evaluator
        .evaluate(&selected_transform)
        .expect("transform selected tracks");
    assert_frequencies(&selected, &[450.0, 890.0]);
    assert_eq!(
        observations(&selected)
            .iter()
            .map(|observation| observation.observation.track_id.as_ref().unwrap().as_str())
            .collect::<Vec<_>>(),
        ["track2", "track3"]
    );

    let frozen = evaluator
        .evaluate(&frozen_transform)
        .expect("transform frozen track");
    assert_frequencies(&frozen, &[880.0]);
    assert_eq!(
        observations(&frozen)[0]
            .observation
            .track_id
            .as_ref()
            .unwrap()
            .as_str(),
        "track2"
    );
}

#[test]
fn invalid_parameters_and_invalid_results_are_rejected() {
    assert!(serde_json::from_str::<FrequencyTransformMode>(
        r#"{"mode":"multiplicative_around_pivot","ratio":2.0}"#
    )
    .is_err());
    for mode in [
        FrequencyTransformMode::Additive { delta_hz: f64::NAN },
        FrequencyTransformMode::Multiplicative { ratio: 0.0 },
        FrequencyTransformMode::Multiplicative {
            ratio: f64::INFINITY,
        },
        FrequencyTransformMode::MultiplicativeAroundPivot {
            ratio: 1.0,
            pivot_hz: -1.0,
        },
        FrequencyTransformMode::MultiplicativeAroundPivot {
            ratio: 0.0,
            pivot_hz: 440.0,
        },
        FrequencyTransformMode::Exponential {
            exponent: 0.0,
            pivot_hz: 440.0,
        },
        FrequencyTransformMode::Exponential {
            exponent: -1.0,
            pivot_hz: 440.0,
        },
        FrequencyTransformMode::Exponential {
            exponent: f64::NAN,
            pivot_hz: 440.0,
        },
        FrequencyTransformMode::Exponential {
            exponent: 1.0,
            pivot_hz: -1.0,
        },
        FrequencyTransformMode::Invert {
            pivot_hz: f64::INFINITY,
        },
    ] {
        let (mut session, _) = fixture();
        add_transform(
            &mut session,
            "node_invalid_transform",
            NodeId::new("node_source").expect("source node"),
            mode,
            None,
        );
        assert!(session.validate().is_err());
    }

    let (mut session, assets) = fixture();
    let source_node = NodeId::new("node_source").expect("source node");
    let zero_result = add_transform(
        &mut session,
        "node_zero_result",
        source_node.clone(),
        FrequencyTransformMode::Additive { delta_hz: -220.0 },
        None,
    );
    let non_finite_result = add_transform(
        &mut session,
        "node_non_finite_result",
        source_node.clone(),
        FrequencyTransformMode::Multiplicative { ratio: 1e308 },
        None,
    );
    let negative_pivoted_result = add_transform(
        &mut session,
        "node_negative_pivoted_result",
        source_node,
        FrequencyTransformMode::MultiplicativeAroundPivot {
            ratio: 3.0,
            pivot_hz: 440.0,
        },
        None,
    );
    let directory = tempfile::tempdir().expect("temporary directory");
    let original_path = directory.path().join("original.spivac");
    let loaded = save_and_load(&original_path, &session, &assets);
    let mut evaluator = evaluator(&loaded);
    assert!(evaluator.evaluate(&zero_result).is_err());
    assert!(evaluator.evaluate(&non_finite_result).is_err());
    assert!(evaluator.evaluate(&negative_pivoted_result).is_err());
}
