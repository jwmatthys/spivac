use hound::{SampleFormat, WavSpec, WavWriter};
use rustfft::num_complex::Complex;
use spivac::analysis_engine::{load_wav, AnalysisEngine, AnalysisFrame, AnalysisParameters};
use std::error::Error;
use std::mem::size_of;
use std::time::Instant;

const SAMPLE_RATE: u32 = 48_000;

fn main() -> Result<(), Box<dyn Error>> {
    let seconds: usize = std::env::args()
        .nth(1)
        .ok_or("pass one duration: 10, 60, or 300 seconds")?
        .parse()?;
    if ![10, 60, 300].contains(&seconds) {
        return Err("duration must be 10, 60, or 300 seconds".into());
    }

    let directory = tempfile::tempdir()?;
    let path = directory.path().join(format!("analysis-{seconds}s.wav"));
    write_wav(&path, seconds)?;

    let start = Instant::now();
    let audio = load_wav(&path)?;
    let load_time = start.elapsed();

    let start = Instant::now();
    let frames =
        AnalysisEngine::default().generate_frames(&audio, AnalysisParameters::default())?;
    let analysis_time = start.elapsed();

    let audio_bytes = audio.samples.capacity() * size_of::<f32>();
    let frame_bytes = frames.capacity() * size_of::<AnalysisFrame>();
    let bin_bytes: usize = frames
        .iter()
        .map(|frame| frame.bins.capacity() * size_of::<Complex<f32>>())
        .sum();

    println!(
        "duration_s={seconds} sample_rate={SAMPLE_RATE} samples={} frames={} load_ms={:.3} analysis_ms={:.3} decoded_audio_bytes={audio_bytes} frame_metadata_bytes={frame_bytes} spectral_bins_bytes={bin_bytes} retained_bytes={}",
        audio.samples.len(),
        frames.len(),
        load_time.as_secs_f64() * 1_000.0,
        analysis_time.as_secs_f64() * 1_000.0,
        audio_bytes + frame_bytes + bin_bytes,
    );
    Ok(())
}

fn write_wav(path: &std::path::Path, seconds: usize) -> Result<(), Box<dyn Error>> {
    let spec = WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };
    let mut writer = WavWriter::create(path, spec)?;
    let sample_count = seconds * SAMPLE_RATE as usize;
    for index in 0..sample_count {
        let phase = std::f32::consts::TAU * 440.0 * index as f32 / SAMPLE_RATE as f32;
        writer.write_sample((phase.sin() * 16_383.0) as i16)?;
    }
    writer.finalize()?;
    Ok(())
}
