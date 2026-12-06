use super::*;
use crate::session::{parse_unique_json, save, LoadedSession};
use std::collections::BTreeMap;

fn example() -> (tempfile::TempDir, Session) {
    let document = include_str!("../../../docs/SESSION_FILE_FORMAT.md");
    let mut blocks = document.split("```json\n").skip(1);
    let chunk = blocks
        .next()
        .expect("chunk")
        .split("```")
        .next()
        .expect("chunk end");
    let json = blocks
        .next()
        .expect("manifest")
        .split("```")
        .next()
        .expect("manifest end");
    let session: Session = parse_unique_json(json.as_bytes()).expect("parse");
    let assets = BTreeMap::from([(
        "analyses/an1/chunk-0.jsonl".into(),
        chunk.as_bytes().to_vec(),
    )]);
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
