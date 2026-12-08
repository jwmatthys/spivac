use hound::{SampleFormat, WavSpec, WavWriter};
use sha2::{Digest, Sha256};
use spivac::analysis_engine::{
    convert_to_persistable_analysis, detect_peaks, load_wav, track_peaks,
    AnalysisConversionParameters, AnalysisEngine, AnalysisFrame, AnalysisParameters, DetectedPeak,
    PeakDetectionParameters, PersistableAnalysis, TrackingParameters, WindowFunction,
};
use spivac::domain::{AnalysisFrame as PersistedFrame, AnalysisId, NodeId, Session, SourceId};
use spivac::evaluation::Evaluator;
use spivac::session::{save, LoadedSession};
use std::collections::BTreeMap;
use std::path::Path;

#[path = "support/session_example.rs"]
mod session_example;

const SAMPLE_RATE_HZ: u32 = 8_192;
const FFT_SIZE: usize = 1_024;
const HOP_SIZE: usize = 256;
const FRAME_COUNT: usize = 8;

fn write_tone_wav(path: &Path, frequencies_hz: &[f32]) -> Vec<u8> {
    let sample_count = FFT_SIZE + HOP_SIZE * (FRAME_COUNT - 1);
    let spec = WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE_HZ,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("create WAV");
    for index in 0..sample_count {
        let sample: f32 = frequencies_hz
            .iter()
            .map(|frequency| {
                (std::f32::consts::TAU * frequency * index as f32 / SAMPLE_RATE_HZ as f32).sin()
                    * 0.5
            })
            .sum();
        writer
            .write_sample((sample * 32_767.0) as i16)
            .expect("write WAV sample");
    }
    writer.finalize().expect("finalize WAV");
    std::fs::read(path).expect("read WAV bytes")
}

fn pipeline(
    path: &Path,
) -> (
    Vec<AnalysisFrame>,
    Vec<Vec<DetectedPeak>>,
    Vec<spivac::analysis_engine::Track>,
) {
    let audio = load_wav(path).expect("load WAV");
    let analysis_parameters = AnalysisParameters {
        fft_size: FFT_SIZE,
        hop_size: HOP_SIZE,
        window_function: WindowFunction::Hann,
    };
    let mut engine = AnalysisEngine::default();
    let frames = engine
        .generate_frames(&audio, analysis_parameters)
        .expect("generate frames");
    let peak_parameters = PeakDetectionParameters {
        min_magnitude: 100.0,
        min_frequency_hz: 20.0,
        max_frequency_hz: SAMPLE_RATE_HZ as f32 / 2.0,
    };
    let peaks: Vec<Vec<DetectedPeak>> = frames
        .iter()
        .map(|frame| detect_peaks(frame, peak_parameters).expect("detect peaks"))
        .collect();
    let tracking =
        track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track peaks");
    (frames, peaks, tracking.tracks)
}

fn documented_session() -> Session {
    let (_, manifest) =
        session_example::documented_examples(include_str!("../../docs/SESSION_FILE_FORMAT.md"));
    serde_json::from_str(&manifest).expect("documented session")
}

fn conversion_parameters(
    analysis_id: AnalysisId,
    source_id: SourceId,
) -> AnalysisConversionParameters {
    AnalysisConversionParameters {
        analysis_id,
        source_id,
        sample_rate_hz: SAMPLE_RATE_HZ,
        analysis_parameters: AnalysisParameters {
            fft_size: FFT_SIZE,
            hop_size: HOP_SIZE,
            window_function: WindowFunction::Hann,
        },
        peak_detection_parameters: PeakDetectionParameters {
            min_magnitude: 100.0,
            min_frequency_hz: 20.0,
            max_frequency_hz: SAMPLE_RATE_HZ as f32 / 2.0,
        },
        tracking_parameters: TrackingParameters::default(),
    }
}

fn install_analysis(session: &mut Session, converted: &PersistableAnalysis, wav_bytes: &[u8]) {
    let source = session
        .sources
        .iter_mut()
        .find(|source| source.id == converted.analysis.source_id)
        .expect("analysis source");
    source.sample_rate_hz = u64::from(SAMPLE_RATE_HZ);
    source.channels = 1;
    source.duration_samples = (FFT_SIZE + HOP_SIZE * (FRAME_COUNT - 1)) as u64;
    source.sha256 = hex_digest(wav_bytes);
    let analysis_index = session
        .analyses
        .iter()
        .position(|analysis| analysis.id == converted.analysis.id)
        .expect("analysis slot");
    session.analyses[analysis_index] = converted.analysis.clone();
}

fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

#[test]
fn wav_sine_converts_saves_loads_verifies_and_evaluates() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let wav_path = directory.path().join("sine.wav");
    let wav_bytes = write_tone_wav(&wav_path, &[440.0]);
    let (frames, peaks, tracks) = pipeline(&wav_path);
    let mut session = documented_session();
    let analysis_id = session.analyses[0].id.clone();
    let source_id = session.sources[0].id.clone();
    let converted = convert_to_persistable_analysis(
        conversion_parameters(analysis_id.clone(), source_id),
        &frames,
        &peaks,
        &tracks,
    )
    .expect("convert analysis");

    assert_eq!(converted.analysis.frame_count, FRAME_COUNT as u64);
    assert_eq!(converted.analysis.track_ids.len(), 1);
    assert_eq!(converted.assets.len(), 1);
    install_analysis(&mut session, &converted, &wav_bytes);

    let session_path = directory.path().join("converted.spivac");
    save(&session_path, &session, &converted.assets).expect("save converted session");
    let loaded = LoadedSession::open(&session_path).expect("load converted session");
    assert_eq!(loaded.session.analyses[0], converted.analysis);

    let mut store = loaded.analysis_store(&analysis_id).expect("analysis store");
    store.verify_all().expect("verify persisted analysis");
    let first_frame = store.frame(0).expect("first frame");
    assert_eq!(first_frame.sample_index, 0);
    assert_eq!(first_frame.observations.len(), 1);
    assert_eq!(first_frame.observations[0].id.as_str(), "obs_0_55");
    assert_eq!(first_frame.observations[0].frequency_hz, 440.0);
    assert_eq!(
        first_frame.observations[0].track_id.as_ref(),
        converted.analysis.track_ids.first()
    );

    let stored_track = store
        .track(&converted.analysis.track_ids[0])
        .expect("stored track");
    assert_eq!(stored_track.len(), FRAME_COUNT);
    assert!(stored_track
        .iter()
        .enumerate()
        .all(|(index, (frame_index, observation))| {
            *frame_index == index as u64 && observation.frequency_hz == 440.0
        }));

    let stores = BTreeMap::from([(
        analysis_id,
        loaded
            .analysis_store(&converted.analysis.id)
            .expect("analysis store for evaluator"),
    )]);
    let mut evaluator = Evaluator::new(&loaded.session, stores).expect("evaluator");
    let view = evaluator
        .evaluate(&NodeId::new("node_source").expect("source node"))
        .expect("evaluate stored source");
    assert_eq!(view.frames.len(), FRAME_COUNT);
    assert_eq!(
        view.frames[0].observations[0].observation.frequency_hz,
        440.0
    );
}

#[test]
fn multiple_tracks_have_deterministic_ids_and_ordered_observations() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let wav_path = directory.path().join("two-tones.wav");
    write_tone_wav(&wav_path, &[440.0, 880.0]);
    let (frames, peaks, tracks) = pipeline(&wav_path);
    let session = documented_session();
    let parameters = conversion_parameters(
        session.analyses[0].id.clone(),
        session.sources[0].id.clone(),
    );

    let first = convert_to_persistable_analysis(parameters.clone(), &frames, &peaks, &tracks)
        .expect("first conversion");
    let second = convert_to_persistable_analysis(parameters, &frames, &peaks, &tracks)
        .expect("second conversion");

    assert_eq!(first, second);
    assert_eq!(first.analysis.track_ids.len(), 2);
    assert_eq!(
        first
            .analysis
            .track_ids
            .iter()
            .map(|track_id| track_id.as_str())
            .collect::<Vec<_>>(),
        ["track_0000000000000000", "track_0000000000000001"]
    );

    let chunk = first.assets.values().next().expect("analysis chunk");
    let first_line = chunk
        .split(|byte| *byte == b'\n')
        .next()
        .expect("JSONL frame");
    let stored_frame: PersistedFrame =
        serde_json::from_slice(first_line).expect("persisted analysis frame");
    assert_eq!(
        stored_frame
            .observations
            .iter()
            .map(|observation| observation.frequency_hz)
            .collect::<Vec<_>>(),
        [440.0, 880.0]
    );
    assert_eq!(
        stored_frame
            .observations
            .iter()
            .map(|observation| observation.id.as_str())
            .collect::<Vec<_>>(),
        ["obs_0_55", "obs_0_110"]
    );
    assert_eq!(
        stored_frame
            .observations
            .iter()
            .map(|observation| observation.track_id.as_ref().unwrap())
            .collect::<Vec<_>>(),
        first.analysis.track_ids.iter().collect::<Vec<_>>()
    );
}

#[test]
fn empty_analysis_converts_without_creating_chunk_or_track_records() {
    let session = documented_session();
    let parameters = conversion_parameters(
        session.analyses[0].id.clone(),
        session.sources[0].id.clone(),
    );
    let converted =
        convert_to_persistable_analysis(parameters, &[], &[], &[]).expect("convert empty");

    assert_eq!(converted.analysis.frame_count, 0);
    assert!(converted.analysis.track_ids.is_empty());
    assert!(converted.analysis.chunks.is_empty());
    assert!(converted.assets.is_empty());
}

#[test]
fn rejects_zero_frequency_peaks_that_the_persisted_schema_cannot_represent() {
    let session = documented_session();
    let parameters = conversion_parameters(
        session.analyses[0].id.clone(),
        session.sources[0].id.clone(),
    );
    let frames = vec![AnalysisFrame {
        frame_index: 0,
        timestamp_seconds: 0.0,
        sample_offset: 0,
        bins: vec![rustfft::num_complex::Complex::new(0.0, 0.0); FFT_SIZE / 2 + 1],
        fft_size: FFT_SIZE,
        hop_size: HOP_SIZE,
        sample_rate_hz: SAMPLE_RATE_HZ,
    }];
    let peaks = vec![vec![DetectedPeak {
        bin_index: 0,
        frequency_hz: 0.0,
        magnitude: 100.0,
        phase_radians: 0.0,
    }]];
    let tracks =
        track_peaks(&frames, &peaks, TrackingParameters::default()).expect("track DC observation");

    let error = convert_to_persistable_analysis(parameters, &frames, &peaks, &tracks.tracks)
        .expect_err("zero-frequency observation is not representable");
    assert!(error.to_string().contains("invalid peak"));
}
