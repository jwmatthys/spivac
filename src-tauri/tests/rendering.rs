use spivac::domain::{AnalysisId, Extensions, MaterialKind, Observation, ObservationId, TrackId};
use spivac::evaluation::{ComputedFrame, ComputedObservation, ComputedView};
use spivac::rendering::render_material;

fn observation(
    id: &str,
    frequency: f64,
    amplitude: f64,
    track: Option<&str>,
) -> ComputedObservation {
    ComputedObservation {
        analysis_id: AnalysisId::new("analysis").unwrap(),
        observation: Observation {
            id: ObservationId::new(id).unwrap(),
            frequency_hz: frequency,
            amplitude,
            phase_radians: Some(0.0),
            track_id: track.map(|value| TrackId::new(value).unwrap()),
            extensions: Extensions::new(),
        },
    }
}

fn frame(index: u64, time: f64, observations: Vec<ComputedObservation>) -> ComputedFrame {
    ComputedFrame {
        frame_index: index,
        timestamp_seconds: time,
        observations,
    }
}

#[test]
fn static_frame_has_two_seconds_with_envelope_and_audible_frequency() {
    let view = ComputedView {
        kind: MaterialKind::Static,
        frames: vec![frame(0, 3.0, vec![observation("one", 440.0, 800.0, None)])],
    };
    let audio = render_material(&view, 3.0).unwrap();
    assert_eq!(audio.sample_rate, 48_000);
    assert_eq!(audio.samples.len(), 96_000);
    assert_eq!(audio.samples[0], 0.0);
    assert_eq!(*audio.samples.last().unwrap(), 0.0);
    assert!(audio.samples[100].abs() < 0.1);
    for (index, envelope) in [(480, 0.5), (960, 1.0), (95_519, 0.5)] {
        let expected =
            0.8 * envelope * (std::f64::consts::TAU * 440.0 * index as f64 / 48_000.0).sin();
        assert!((f64::from(audio.samples[index]) - expected).abs() < 0.001);
    }
    let middle = &audio.samples[24_000..72_000];
    assert!(middle.iter().any(|sample| sample.abs() > 0.79));
    assert!(middle.iter().all(|sample| sample.abs() <= 0.8));
    let crossings = middle
        .windows(2)
        .filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0)
        .count();
    assert!((439..=441).contains(&crossings), "observed {crossings} Hz");
}

#[test]
fn untracked_temporal_observations_are_not_discarded() {
    let view = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![
            frame(0, 0.0, vec![observation("one", 440.0, 1.0, None)]),
            frame(1, 0.25, Vec::new()),
        ],
    };
    let audio = render_material(&view, 0.0).unwrap();
    assert!(audio.samples[1_000..3_000]
        .iter()
        .any(|sample| sample.abs() > 0.5));
    assert!(audio.samples[10_000..11_000]
        .iter()
        .all(|sample| sample.abs() < 0.2));
}

#[test]
fn temporal_playhead_preserves_timestamp_duration_and_renders_untracked_observations() {
    let view = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![
            frame(0, 1.0, vec![observation("a", 220.0, 2.0, Some("track"))]),
            frame(
                1,
                1.5,
                vec![
                    observation("b", 440.0, 2.0, Some("track")),
                    observation("c", 660.0, 1.0, None),
                ],
            ),
            frame(2, 2.0, vec![observation("d", 440.0, 2.0, Some("track"))]),
        ],
    };
    let full = render_material(&view, 1.0).unwrap();
    let tail = render_material(&view, 1.5).unwrap();
    assert_eq!(full.samples.len(), 48_000);
    assert_eq!(tail.samples.len(), 24_000);
    assert!(tail.samples.iter().any(|sample| sample.abs() > 0.1));
    assert!(render_material(&view, 2.0).is_err());
    assert!(render_material(&view, 0.9).is_err());
}

#[test]
fn nyquist_and_invalid_materials_are_handled_explicitly() {
    let mut view = ComputedView {
        kind: MaterialKind::Static,
        frames: vec![frame(0, 0.0, vec![observation("one", 24_000.0, 1.0, None)])],
    };
    assert!(render_material(&view, 0.0)
        .unwrap()
        .samples
        .iter()
        .all(|sample| *sample == 0.0));
    view.frames[0].observations[0].observation.frequency_hz = f64::NAN;
    assert!(render_material(&view, 0.0).is_err());
    view.frames[0].observations[0].observation.frequency_hz = 440.0;
    view.frames.push(frame(1, 0.1, Vec::new()));
    assert!(render_material(&view, 0.0).is_err());
    view.frames.clear();
    assert!(render_material(&view, 0.0).is_err());
}
