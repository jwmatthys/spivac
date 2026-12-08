use rustfft::num_complex::Complex;
use spivac::analysis_engine::{
    detect_peaks, track_peaks, AnalysisEngine, AnalysisFrame, AnalysisParameters, AudioBuffer,
    DetectedPeak, PeakDetectionParameters, Track, TrackingError, TrackingParameters,
    WindowFunction,
};

const SAMPLE_RATE_HZ: u32 = 8_192;
const FFT_SIZE: usize = 1_024;
const HOP_SIZE: usize = 256;

fn analyze_tones(
    frequencies_hz: &[f32],
    frame_count: usize,
) -> (Vec<AnalysisFrame>, Vec<Vec<DetectedPeak>>) {
    let sample_count = FFT_SIZE + HOP_SIZE * (frame_count - 1);
    let samples = (0..sample_count)
        .map(|index| {
            frequencies_hz
                .iter()
                .map(|frequency| {
                    (std::f32::consts::TAU * frequency * index as f32 / SAMPLE_RATE_HZ as f32).sin()
                        * 0.5
                })
                .sum()
        })
        .collect();
    let audio = AudioBuffer {
        samples,
        sample_rate_hz: SAMPLE_RATE_HZ,
        source_channels: 1,
    };
    let frames = AnalysisEngine::default()
        .generate_frames(
            &audio,
            AnalysisParameters {
                fft_size: FFT_SIZE,
                hop_size: HOP_SIZE,
                window_function: WindowFunction::Hann,
            },
        )
        .expect("generate frames");
    let peak_parameters = PeakDetectionParameters {
        min_magnitude: 100.0,
        min_frequency_hz: 20.0,
        max_frequency_hz: SAMPLE_RATE_HZ as f32 / 2.0,
    };
    let peaks = frames
        .iter()
        .map(|frame| detect_peaks(frame, peak_parameters).expect("detect peaks"))
        .collect();
    (frames, peaks)
}

fn metadata_frame(frame_index: u64) -> AnalysisFrame {
    AnalysisFrame {
        frame_index,
        timestamp_seconds: frame_index as f64 / 100.0,
        sample_offset: frame_index * HOP_SIZE as u64,
        bins: vec![Complex::new(0.0, 0.0); FFT_SIZE / 2 + 1],
        fft_size: FFT_SIZE,
        hop_size: HOP_SIZE,
        sample_rate_hz: SAMPLE_RATE_HZ,
    }
}

fn peak(frequency_hz: f32) -> DetectedPeak {
    DetectedPeak {
        bin_index: (frequency_hz * FFT_SIZE as f32 / SAMPLE_RATE_HZ as f32).round() as usize,
        frequency_hz,
        magnitude: 100.0,
        phase_radians: 0.0,
    }
}

fn manual_frames_and_peaks(
    frequencies_per_frame: &[&[f32]],
) -> (Vec<AnalysisFrame>, Vec<Vec<DetectedPeak>>) {
    let frames = (0..frequencies_per_frame.len())
        .map(|index| metadata_frame(index as u64))
        .collect();
    let peaks = frequencies_per_frame
        .iter()
        .map(|frequencies| {
            frequencies
                .iter()
                .map(|&frequency| peak(frequency))
                .collect()
        })
        .collect();
    (frames, peaks)
}

fn track(frames: &[AnalysisFrame], peaks: &[Vec<DetectedPeak>]) -> Vec<Track> {
    track_peaks(frames, peaks, TrackingParameters::default())
        .expect("track peaks")
        .tracks
}

#[test]
fn follows_a_single_stable_sine_across_frames() {
    let (frames, peaks) = analyze_tones(&[440.0], 8);
    let result = track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track sine");

    assert_eq!(result.tracks.len(), 1);
    assert_eq!(result.assignment_count, 7);
    let track = &result.tracks[0];
    assert_eq!(track.start_frame_index, 0);
    assert_eq!(track.end_frame_index, 7);
    assert_eq!(track.observations.len(), 8);
    assert!(track
        .observations
        .iter()
        .all(|observation| observation.frequency_hz == 440.0));
}

#[test]
fn tracks_two_independent_tones_one_to_one() {
    let (frames, peaks) = analyze_tones(&[440.0, 880.0], 8);
    let result = track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track tones");

    assert_eq!(result.tracks.len(), 2);
    assert_eq!(result.assignment_count, 14);
    assert_eq!(
        result
            .tracks
            .iter()
            .map(|track| track.observations.len())
            .collect::<Vec<_>>(),
        [8, 8]
    );
    assert_eq!(
        result
            .tracks
            .iter()
            .map(|track| track.observations[0].frequency_hz)
            .collect::<Vec<_>>(),
        [440.0, 880.0]
    );
}

#[test]
fn frequency_cost_assigns_crossing_peaks_without_claiming_physical_identity() {
    let (frames, peaks) = manual_frames_and_peaks(&[
        &[440.0, 480.0],
        &[450.0, 470.0],
        &[470.0, 450.0],
        &[480.0, 440.0],
    ]);
    let tracks = track(&frames, &peaks);

    assert_eq!(tracks.len(), 2);
    assert_eq!(
        tracks[0]
            .observations
            .iter()
            .map(|observation| observation.frequency_hz)
            .collect::<Vec<_>>(),
        [440.0, 450.0, 450.0, 440.0]
    );
    assert_eq!(
        tracks[1]
            .observations
            .iter()
            .map(|observation| observation.frequency_hz)
            .collect::<Vec<_>>(),
        [480.0, 470.0, 470.0, 480.0]
    );
}

#[test]
fn hungarian_assignment_beats_greedy_pairing_and_keeps_matches_unique() {
    let (frames, peaks) = manual_frames_and_peaks(&[&[100.0, 110.0], &[109.0, 111.0]]);
    let result = track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track peaks");

    assert_eq!(result.assignment_count, 2);
    assert_eq!(
        result.tracks[0]
            .observations
            .iter()
            .map(|observation| observation.frequency_hz)
            .collect::<Vec<_>>(),
        [100.0, 109.0]
    );
    assert_eq!(
        result.tracks[1]
            .observations
            .iter()
            .map(|observation| observation.frequency_hz)
            .collect::<Vec<_>>(),
        [110.0, 111.0]
    );
}

#[test]
fn appearance_and_disappearance_create_and_end_tracks_without_resurrection() {
    let (frames, peaks) = manual_frames_and_peaks(&[&[440.0, 880.0], &[440.0], &[440.0, 880.0]]);
    let tracks = track(&frames, &peaks);

    assert_eq!(tracks.len(), 3);
    assert_eq!(
        (tracks[0].start_frame_index, tracks[0].end_frame_index),
        (0, 2)
    );
    assert_eq!(
        (tracks[1].start_frame_index, tracks[1].end_frame_index),
        (0, 0)
    );
    assert_eq!(
        (tracks[2].start_frame_index, tracks[2].end_frame_index),
        (2, 2)
    );
    assert_ne!(tracks[1].id, tracks[2].id);
}

#[test]
fn a_brief_silence_terminates_tracks_without_gap_filling() {
    let (frames, peaks) = manual_frames_and_peaks(&[&[440.0], &[], &[440.0]]);
    let result = track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track peaks");

    assert_eq!(result.tracks.len(), 2);
    assert_eq!(result.assignment_count, 0);
    assert!(result
        .tracks
        .iter()
        .all(|track| track.observations.len() == 1));
    assert_eq!(result.tracks[0].end_frame_index, 0);
    assert_eq!(result.tracks[1].start_frame_index, 2);
}

#[test]
fn frequency_gate_and_nonconsecutive_frames_break_tracks() {
    let (frames, peaks) = manual_frames_and_peaks(&[&[440.0], &[491.0], &[491.0], &[491.0]]);
    let mut skipped_frame = frames;
    skipped_frame[2].frame_index = 3;
    skipped_frame[3].frame_index = 4;
    let result =
        track_peaks(&skipped_frame, &peaks, TrackingParameters::default()).expect("track peaks");

    assert_eq!(result.tracks.len(), 3);
    assert_eq!(result.assignment_count, 1);
    assert_eq!(
        result
            .tracks
            .iter()
            .map(|track| track.observations.len())
            .collect::<Vec<_>>(),
        [1, 1, 2]
    );
}

#[test]
fn repeated_analysis_produces_identical_peaks_and_tracks() {
    let (first_frames, first_peaks) = analyze_tones(&[440.0, 880.0], 8);
    let (second_frames, second_peaks) = analyze_tones(&[440.0, 880.0], 8);
    let first_tracks = track(&first_frames, &first_peaks);
    let second_tracks = track(&second_frames, &second_peaks);

    assert_eq!(first_peaks, second_peaks);
    assert_eq!(first_tracks, second_tracks);
}

#[test]
fn rejects_mismatched_inputs_and_invalid_tracking_parameters() {
    let frames = [metadata_frame(0)];
    let no_peaks: [Vec<DetectedPeak>; 0] = [];
    assert!(matches!(
        track_peaks(&frames, &no_peaks, TrackingParameters::default()),
        Err(TrackingError::FrameCountMismatch { .. })
    ));

    assert!(matches!(
        track_peaks(
            &frames,
            &[Vec::new()],
            TrackingParameters {
                max_frequency_deviation_hz: f32::NAN
            }
        ),
        Err(TrackingError::InvalidFrequencyDeviation)
    ));
}
