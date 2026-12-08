use hound::{SampleFormat, WavSpec, WavWriter};
use rustfft::num_complex::Complex;
use spivac::analysis_engine::{
    detect_peaks, load_wav, track_peaks, AnalysisEngine, AnalysisFrame, AnalysisParameters,
    DetectedPeak, PeakDetectionParameters, Track, TrackObservation, TrackingParameters,
};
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
    let frame_generation_time = start.elapsed();

    let peak_parameters = PeakDetectionParameters {
        min_magnitude: 150.0,
        ..PeakDetectionParameters::default()
    };
    let mut total_peak_count = 0;
    let mut min_peaks_per_frame = usize::MAX;
    let mut max_peaks_per_frame = 0;
    let mut peaks_per_frame = Vec::with_capacity(frames.len());
    let start = Instant::now();
    for frame in &frames {
        let peaks = detect_peaks(frame, peak_parameters)?;
        let peak_count = peaks.len();
        total_peak_count += peak_count;
        min_peaks_per_frame = min_peaks_per_frame.min(peak_count);
        max_peaks_per_frame = max_peaks_per_frame.max(peak_count);
        peaks_per_frame.push(peaks);
    }
    let peak_detection_time = start.elapsed();
    let mean_peaks_per_frame = total_peak_count as f64 / frames.len() as f64;

    let start = Instant::now();
    let tracking = track_peaks(&frames, &peaks_per_frame, TrackingParameters::default())?;
    let tracking_time = start.elapsed();

    let audio_bytes = audio.samples.capacity() * size_of::<f32>();
    let frame_bytes = frames.capacity() * size_of::<AnalysisFrame>();
    let bin_bytes: usize = frames
        .iter()
        .map(|frame| frame.bins.capacity() * size_of::<Complex<f32>>())
        .sum();
    let peak_frame_bytes = peaks_per_frame.capacity() * size_of::<Vec<DetectedPeak>>();
    let peak_bytes: usize = peaks_per_frame
        .iter()
        .map(|peaks| peaks.capacity() * size_of::<DetectedPeak>())
        .sum();
    let track_bytes = tracking.tracks.capacity() * size_of::<Track>();
    let observation_bytes: usize = tracking
        .tracks
        .iter()
        .map(|track| track.observations.capacity() * size_of::<TrackObservation>())
        .sum();
    let retained_bytes = audio_bytes
        + frame_bytes
        + bin_bytes
        + peak_frame_bytes
        + peak_bytes
        + track_bytes
        + observation_bytes;

    println!(
        "duration_s={seconds} sample_rate={SAMPLE_RATE} samples={} frames={} load_ms={:.3} frame_generation_ms={:.3} peak_detection_ms={:.3} tracking_ms={:.3} peak_count_total={total_peak_count} peaks_per_frame_min={min_peaks_per_frame} peaks_per_frame_mean={mean_peaks_per_frame:.3} peaks_per_frame_max={max_peaks_per_frame} track_count={} assignment_count={} decoded_audio_bytes={audio_bytes} frame_metadata_bytes={frame_bytes} spectral_bins_bytes={bin_bytes} peak_vector_bytes={} peak_data_bytes={peak_bytes} track_metadata_bytes={track_bytes} observation_bytes={observation_bytes} retained_bytes={retained_bytes}",
        audio.samples.len(),
        frames.len(),
        load_time.as_secs_f64() * 1_000.0,
        frame_generation_time.as_secs_f64() * 1_000.0,
        peak_detection_time.as_secs_f64() * 1_000.0,
        tracking_time.as_secs_f64() * 1_000.0,
        tracking.tracks.len(),
        tracking.assignment_count,
        peak_frame_bytes,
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
