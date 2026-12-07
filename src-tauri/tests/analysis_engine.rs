use hound::{SampleFormat, WavSpec, WavWriter};
use spivac::analysis_engine::{
    load_wav, AnalysisEngine, AnalysisEngineError, AnalysisParameters, AudioBuffer, WindowFunction,
};
use std::path::{Path, PathBuf};

fn write_pcm_wav(
    path: &Path,
    bits_per_sample: u16,
    sample_rate: u32,
    channels: u16,
    samples: &[i32],
) {
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec).expect("create PCM WAV");
    for &sample in samples {
        writer.write_sample(sample).expect("write PCM sample");
    }
    writer.finalize().expect("finalize PCM WAV");
}

fn write_float_wav(path: &Path, sample_rate: u32, samples: &[f32]) {
    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(path, spec).expect("create float WAV");
    for &sample in samples {
        writer.write_sample(sample).expect("write float sample");
    }
    writer.finalize().expect("finalize float WAV");
}

fn wav_path(directory: &tempfile::TempDir, name: &str) -> PathBuf {
    directory.path().join(name)
}

#[test]
fn loads_and_normalizes_16_24_and_32_bit_pcm() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for bits in [16_u16, 24, 32] {
        let denominator = 1_i64 << (bits - 1);
        let values = [-denominator, -(denominator / 2), 0, denominator - 1];
        let path = wav_path(&directory, &format!("pcm-{bits}.wav"));
        let input: Vec<i32> = values.iter().map(|&sample| sample as i32).collect();
        write_pcm_wav(&path, bits, 44_100, 1, &input);

        let audio = load_wav(&path).expect("load PCM WAV");
        assert_eq!(audio.sample_rate_hz, 44_100);
        assert_eq!(audio.source_channels, 1);
        assert_eq!(audio.samples.len(), values.len());
        for (actual, sample) in audio.samples.iter().zip(values) {
            let expected = sample as f64 / denominator as f64;
            assert!((f64::from(*actual) - expected).abs() < 1e-7);
        }
    }
}

#[test]
fn loads_float_wav_without_pcm_rescaling() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = wav_path(&directory, "float.wav");
    write_float_wav(&path, 48_000, &[-1.0, -0.25, 0.5, 1.25]);

    let audio = load_wav(path).expect("load float WAV");
    assert_eq!(audio.sample_rate_hz, 48_000);
    assert_eq!(audio.samples, [-1.0, -0.25, 0.5, 1.25]);
}

#[test]
fn stereo_is_downmixed_by_channel_average() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = wav_path(&directory, "stereo.wav");
    write_pcm_wav(&path, 16, 44_100, 2, &[32_767, 32_767, -32_768, 32_767]);

    let audio = load_wav(path).expect("load stereo WAV");
    assert_eq!(audio.source_channels, 2);
    assert_eq!(audio.samples.len(), 2);
    assert!((audio.samples[0] - 32_767.0 / 32_768.0).abs() < 1e-6);
    assert!((audio.samples[1] - (-1.0 / 65_536.0)).abs() < 1e-7);
}

#[test]
fn preserves_arbitrary_wav_sample_rates() {
    let directory = tempfile::tempdir().expect("temporary directory");
    for sample_rate in [12_345, 32_000, 44_100, 48_000, 96_000] {
        let path = wav_path(&directory, &format!("{sample_rate}.wav"));
        write_pcm_wav(&path, 16, sample_rate, 1, &[0, 0, 0, 0]);
        let audio = load_wav(path).expect("load WAV");
        assert_eq!(audio.sample_rate_hz, sample_rate);
    }
}

#[test]
fn rejects_unsupported_formats_and_malformed_files() {
    let directory = tempfile::tempdir().expect("temporary directory");

    let path = wav_path(&directory, "three-channels.wav");
    write_pcm_wav(&path, 16, 44_100, 3, &[0, 0, 0]);
    assert!(matches!(
        load_wav(path),
        Err(AnalysisEngineError::UnsupportedChannels(3))
    ));

    let path = wav_path(&directory, "eight-bit.wav");
    write_pcm_wav(&path, 8, 44_100, 1, &[0, 1]);
    assert!(matches!(
        load_wav(path),
        Err(AnalysisEngineError::UnsupportedEncoding { .. })
    ));

    let path = wav_path(&directory, "not-a-wav.wav");
    std::fs::write(&path, b"not a WAV").expect("write malformed file");
    assert!(matches!(
        load_wav(path),
        Err(AnalysisEngineError::Wav { .. })
    ));
}

#[test]
fn rejects_non_finite_float_samples() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = wav_path(&directory, "non-finite.wav");
    write_float_wav(&path, 44_100, &[0.0, f32::NAN]);
    assert!(matches!(
        load_wav(path),
        Err(AnalysisEngineError::NonFiniteSample(1))
    ));
}

#[test]
fn generates_complete_frames_with_stable_start_timestamps() {
    let audio = AudioBuffer {
        samples: (0..17).map(|sample| sample as f32 / 17.0).collect(),
        sample_rate_hz: 44_100,
        source_channels: 1,
    };
    let parameters = AnalysisParameters {
        fft_size: 8,
        hop_size: 4,
        window_function: WindowFunction::Hann,
    };
    let frames = AnalysisEngine::default()
        .generate_frames(&audio, parameters)
        .expect("generate frames");

    assert_eq!(frames.len(), 3);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.frame_index, index as u64);
        assert_eq!(frame.sample_offset, (index * 4) as u64);
        assert_eq!(frame.timestamp_seconds, (index * 4) as f64 / 44_100.0);
        assert_eq!(frame.fft_size, 8);
        assert_eq!(frame.hop_size, 4);
        assert_eq!(frame.sample_rate_hz, 44_100);
        assert_eq!(frame.bins.len(), 5);
    }
}

#[test]
fn frame_count_handles_short_exact_and_trailing_samples() {
    let parameters = AnalysisParameters {
        fft_size: 8,
        hop_size: 4,
        window_function: WindowFunction::Hann,
    };
    for (sample_count, expected_frames) in [(7, 0), (8, 1), (15, 2), (16, 3), (17, 3)] {
        let audio = AudioBuffer {
            samples: vec![0.25; sample_count],
            sample_rate_hz: 48_000,
            source_channels: 1,
        };
        let frames = AnalysisEngine::default()
            .generate_frames(&audio, parameters)
            .expect("generate frames");
        assert_eq!(frames.len(), expected_frames, "{sample_count} samples");
    }
}

#[test]
fn reuses_engine_and_produces_deterministic_raw_fft_bins() {
    let audio = AudioBuffer {
        samples: (0..1024)
            .map(|sample| (std::f32::consts::TAU * 440.0 * sample as f32 / 48_000.0).sin())
            .collect(),
        sample_rate_hz: 48_000,
        source_channels: 1,
    };
    let parameters = AnalysisParameters {
        fft_size: 256,
        hop_size: 64,
        window_function: WindowFunction::Hann,
    };
    let mut engine = AnalysisEngine::default();
    let first = engine
        .generate_frames(&audio, parameters)
        .expect("first analysis");
    let second = engine
        .generate_frames(&audio, parameters)
        .expect("second analysis");
    assert_eq!(first, second);
    assert_eq!(first.len(), 13);
    assert_eq!(first[0].bins.len(), 129);
    assert!(first[0].bins.iter().any(|bin| bin.norm() > 0.0));
}

#[test]
fn rejects_invalid_frame_parameters() {
    let audio = AudioBuffer {
        samples: vec![0.0; 8],
        sample_rate_hz: 48_000,
        source_channels: 1,
    };
    let mut engine = AnalysisEngine::default();
    let invalid_fft = AnalysisParameters {
        fft_size: 1,
        hop_size: 1,
        window_function: WindowFunction::Hann,
    };
    assert!(matches!(
        engine.generate_frames(&audio, invalid_fft),
        Err(AnalysisEngineError::InvalidFftSize)
    ));

    let invalid_hop = AnalysisParameters {
        fft_size: 2,
        hop_size: 0,
        window_function: WindowFunction::Hann,
    };
    assert!(matches!(
        engine.generate_frames(&audio, invalid_hop),
        Err(AnalysisEngineError::InvalidHopSize)
    ));

    let invalid_sample_rate = AudioBuffer {
        sample_rate_hz: 0,
        ..audio
    };
    assert!(matches!(
        engine.generate_frames(&invalid_sample_rate, AnalysisParameters::default()),
        Err(AnalysisEngineError::InvalidSampleRate)
    ));
}
