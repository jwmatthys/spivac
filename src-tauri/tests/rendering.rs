use spivac::domain::{AnalysisId, Extensions, MaterialKind, Observation, ObservationId, TrackId};
use spivac::evaluation::{ComputedFrame, ComputedObservation, ComputedView};
use spivac::exposure;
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
fn temporal_voice_entries_and_exits_fade_over_20ms_across_short_frames() {
    let view = ComputedView {
        kind: MaterialKind::Temporal,
        frames: (0..=30)
            .map(|index| {
                let observations = if (5..=20).contains(&index) {
                    vec![observation(
                        &format!("voice{index}"),
                        1000.0,
                        1.0,
                        Some("voice"),
                    )]
                } else {
                    vec![]
                };
                frame(index, index as f64 * 0.01, observations)
            })
            .collect(),
    };
    let audio = render_material(&view, 0.0).unwrap();
    let sample = |seconds: f64| f64::from(audio.samples[(seconds * 48_000.0).round() as usize]);
    assert!((sample(0.04525) - 0.8 * 0.525 * 0.2625).abs() < 0.002);
    assert!((sample(0.05025) - 0.8 * 0.5125).abs() < 0.002);
    assert!((sample(0.06525) - 0.8).abs() < 0.002);
    assert!((sample(0.20525) - 0.8 * 0.475 * 0.2375).abs() < 0.002);
    assert_eq!(sample(0.21525), 0.0);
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

#[test]
fn temporal_exposure_ranks_each_frame_and_limits_simultaneous_tracks() {
    let view = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![
            frame(
                0,
                0.0,
                vec![
                    observation("a0", 220.0, 3.0, Some("a")),
                    observation("b0", 440.0, 2.0, Some("b")),
                    observation("u0", 880.0, 100.0, None),
                ],
            ),
            frame(
                1,
                0.1,
                vec![
                    observation("a1", 220.0, 1.0, Some("a")),
                    observation("b1", 440.0, 3.0, Some("b")),
                    observation("c1", 110.0, 2.0, Some("c")),
                ],
            ),
            frame(
                2,
                0.2,
                vec![
                    observation("d2", 110.0, 4.0, Some("d")),
                    observation("e2", 220.0, 3.0, Some("e")),
                ],
            ),
        ],
    };
    let ranks = exposure::ranks(&view, view.kind).unwrap();
    assert_eq!(
        ranks,
        vec![
            vec![Some(0), Some(1), None],
            vec![Some(2), Some(0), Some(1)],
            vec![Some(0), Some(1)]
        ]
    );
    assert_eq!(exposure::maximum(&ranks), 3);
    let filtered = exposure::filter(&view, view.kind, 1).unwrap();
    let ids: Vec<_> = filtered
        .frames
        .iter()
        .map(|frame| {
            frame
                .observations
                .iter()
                .map(|o| o.observation.id.as_str())
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(ids, vec![vec!["a0"], vec!["b1"], vec!["d2"]]);
    let two = exposure::filter(&view, view.kind, 2).unwrap();
    assert_eq!(
        two.frames
            .iter()
            .map(|f| f.observations.len())
            .collect::<Vec<_>>(),
        vec![2, 2, 2]
    );
    assert_eq!(view.frames[0].observations.len(), 3);
    assert!(exposure::validate_count(&view, 0).is_err());
    assert!(exposure::validate_count(&view, 4).is_err());
    assert!(exposure::validate_count(&view, 3).is_ok());

    let expected = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![
            frame(0, 0.0, vec![observation("a0", 220.0, 3.0, Some("a"))]),
            frame(1, 0.1, vec![observation("b1", 440.0, 3.0, Some("b"))]),
            frame(2, 0.2, vec![observation("d2", 110.0, 4.0, Some("d"))]),
        ],
    };
    assert_eq!(
        render_material(&filtered, 0.0).unwrap().samples,
        render_material(&expected, 0.0).unwrap().samples
    );
    let frozen = ComputedView {
        kind: MaterialKind::Static,
        frames: vec![view.frames[1].clone()],
    };
    assert_eq!(
        exposure::filter(&frozen, view.kind, 1).unwrap().frames[0].observations,
        expected.frames[1].observations
    );
}

#[test]
fn exposure_ties_and_static_observations_use_amplitude_then_frequency_then_identity() {
    let view = ComputedView {
        kind: MaterialKind::Static,
        frames: vec![frame(
            0,
            0.0,
            vec![
                observation("z", 220.0, 2.0, Some("z")),
                observation("a", 220.0, 2.0, None),
                observation("higher", 440.0, 2.0, None),
                observation("weak", 110.0, 1.0, None),
            ],
        )],
    };
    assert_eq!(
        exposure::ranks(&view, view.kind).unwrap(),
        vec![vec![Some(1), Some(0), Some(2), Some(3)]]
    );
    let filtered = exposure::filter(&view, view.kind, 1).unwrap();
    assert_eq!(
        filtered.frames[0].observations[0].observation.id.as_str(),
        "a"
    );
    let temporal = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![view.frames[0].clone()],
    };
    assert_eq!(
        exposure::ranks(&temporal, temporal.kind).unwrap(),
        vec![vec![Some(0), None, None, None]]
    );
    let tied = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![frame(
            0,
            0.0,
            vec![
                observation("z", 220.0, 2.0, Some("z")),
                observation("a", 220.0, 2.0, Some("a")),
                observation("high", 440.0, 2.0, Some("b")),
            ],
        )],
    };
    assert_eq!(
        exposure::ranks(&tied, tied.kind).unwrap(),
        vec![vec![Some(1), Some(0), Some(2)]]
    );
    let empty = ComputedView {
        kind: MaterialKind::Temporal,
        frames: vec![frame(0, 0.0, vec![observation("u", 440.0, 1.0, None)])],
    };
    assert!(exposure::validate_count(&empty, 0).is_err());
}
