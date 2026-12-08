use hound::{SampleFormat, WavReader};
use rustfft::{num_complex::Complex, FftPlanner};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub mod conversion;
pub mod tracking;
pub use conversion::{
    convert_to_persistable_analysis, AnalysisConversionError, AnalysisConversionParameters,
    PersistableAnalysis,
};
pub(crate) use tracking::hungarian_assignment;
pub use tracking::{
    track_peaks, Track, TrackObservation, TrackingError, TrackingParameters, TrackingResult,
};

#[derive(Debug, Error)]
pub enum AnalysisEngineError {
    #[error("invalid WAV file '{path}': {source}")]
    Wav {
        path: PathBuf,
        #[source]
        source: hound::Error,
    },
    #[error("unsupported WAV channel count {0}; expected mono or stereo")]
    UnsupportedChannels(u16),
    #[error("unsupported WAV encoding: {sample_format:?} with {bits_per_sample} bits")]
    UnsupportedEncoding {
        sample_format: SampleFormat,
        bits_per_sample: u16,
    },
    #[error("WAV sample rate must be greater than zero")]
    InvalidSampleRate,
    #[error("WAV contains a non-finite floating-point sample at index {0}")]
    NonFiniteSample(usize),
    #[error("WAV ends with an incomplete channel frame")]
    IncompleteChannelFrame,
    #[error("FFT size must be at least 2")]
    InvalidFftSize,
    #[error("hop size must be greater than zero")]
    InvalidHopSize,
}

#[derive(Debug)]
pub struct AudioBuffer {
    /// Mono samples normalized from integer PCM to [-1.0, 1.0); float samples are preserved.
    pub samples: Vec<f32>,
    pub sample_rate_hz: u32,
    pub source_channels: u16,
}

/// Load mono or stereo PCM/IEEE-float WAV audio and downmix stereo by averaging its channels.
///
/// Integer PCM is normalized by 2^(bits_per_sample - 1). Float WAV samples are preserved
/// without clipping, allowing finite values outside the nominal [-1.0, 1.0] range.
pub fn load_wav(path: impl AsRef<Path>) -> Result<AudioBuffer, AnalysisEngineError> {
    let path = path.as_ref();
    let mut reader = WavReader::open(path).map_err(|source| AnalysisEngineError::Wav {
        path: path.to_path_buf(),
        source,
    })?;
    let spec = reader.spec();

    if spec.channels != 1 && spec.channels != 2 {
        return Err(AnalysisEngineError::UnsupportedChannels(spec.channels));
    }
    if spec.sample_rate == 0 {
        return Err(AnalysisEngineError::InvalidSampleRate);
    }

    let supported = match spec.sample_format {
        SampleFormat::Int => matches!(spec.bits_per_sample, 16 | 24 | 32),
        SampleFormat::Float => spec.bits_per_sample == 32,
    };
    if !supported {
        return Err(AnalysisEngineError::UnsupportedEncoding {
            sample_format: spec.sample_format,
            bits_per_sample: spec.bits_per_sample,
        });
    }

    let mut mono = Vec::with_capacity(reader.duration() as usize);
    let mut channel_sum = 0.0_f64;
    let mut channels_seen = 0_u16;

    match spec.sample_format {
        SampleFormat::Int => {
            let scale = 2_f64.powi(i32::from(spec.bits_per_sample) - 1);
            for sample in reader.samples::<i32>() {
                let sample = sample.map_err(|source| AnalysisEngineError::Wav {
                    path: path.to_path_buf(),
                    source,
                })?;
                push_channel_sample(
                    f64::from(sample) / scale,
                    spec.channels,
                    &mut channel_sum,
                    &mut channels_seen,
                    &mut mono,
                );
            }
        }
        SampleFormat::Float => {
            for (index, sample) in reader.samples::<f32>().enumerate() {
                let sample = sample.map_err(|source| AnalysisEngineError::Wav {
                    path: path.to_path_buf(),
                    source,
                })?;
                if !sample.is_finite() {
                    return Err(AnalysisEngineError::NonFiniteSample(index));
                }
                push_channel_sample(
                    f64::from(sample),
                    spec.channels,
                    &mut channel_sum,
                    &mut channels_seen,
                    &mut mono,
                );
            }
        }
    }

    if channels_seen != 0 {
        return Err(AnalysisEngineError::IncompleteChannelFrame);
    }

    Ok(AudioBuffer {
        samples: mono,
        sample_rate_hz: spec.sample_rate,
        source_channels: spec.channels,
    })
}

fn push_channel_sample(
    sample: f64,
    channel_count: u16,
    channel_sum: &mut f64,
    channels_seen: &mut u16,
    mono: &mut Vec<f32>,
) {
    *channel_sum += sample;
    *channels_seen += 1;
    if *channels_seen == channel_count {
        mono.push((*channel_sum / f64::from(channel_count)) as f32);
        *channel_sum = 0.0;
        *channels_seen = 0;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowFunction {
    Hann,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalysisParameters {
    pub fft_size: usize,
    pub hop_size: usize,
    pub window_function: WindowFunction,
}

impl Default for AnalysisParameters {
    fn default() -> Self {
        Self {
            fft_size: 2048,
            hop_size: 512,
            window_function: WindowFunction::Hann,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisFrame {
    pub frame_index: u64,
    pub timestamp_seconds: f64,
    pub sample_offset: u64,
    /// Unnormalized complex FFT bins from DC through Nyquist, inclusive.
    pub bins: Vec<Complex<f32>>,
    pub fft_size: usize,
    pub hop_size: usize,
    pub sample_rate_hz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeakDetectionParameters {
    pub min_magnitude: f32,
    pub min_frequency_hz: f32,
    pub max_frequency_hz: f32,
}

impl Default for PeakDetectionParameters {
    fn default() -> Self {
        Self {
            min_magnitude: 1.0,
            min_frequency_hz: 20.0,
            max_frequency_hz: 20_000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedPeak {
    pub bin_index: usize,
    pub frequency_hz: f32,
    pub magnitude: f32,
    pub phase_radians: f32,
}

#[derive(Debug, Error, PartialEq)]
pub enum PeakDetectionError {
    #[error("peak detection minimum magnitude must be finite and non-negative")]
    InvalidMinimumMagnitude,
    #[error("peak detection frequency bounds must be finite and non-negative")]
    InvalidFrequencyBounds,
    #[error("peak detection minimum frequency exceeds maximum frequency")]
    ReversedFrequencyBounds,
    #[error("analysis frame sample rate must be greater than zero")]
    InvalidSampleRate,
    #[error("analysis frame FFT size must be at least 2")]
    InvalidFftSize,
    #[error("analysis frame has {actual} bins; expected {expected}")]
    InvalidBinCount { actual: usize, expected: usize },
    #[error("analysis frame contains a non-finite complex bin at index {0}")]
    NonFiniteBin(usize),
    #[error("analysis frame magnitude is not finite at bin index {0}")]
    NonFiniteMagnitude(usize),
}

/// Detect strict magnitude-spectrum local maxima independently within one frame.
///
/// The returned magnitude is the raw, unnormalized FFT-bin magnitude. Frequency
/// bounds are inclusive; bins at DC and Nyquist are considered using their one
/// available neighbor.
pub fn detect_peaks(
    frame: &AnalysisFrame,
    parameters: PeakDetectionParameters,
) -> Result<Vec<DetectedPeak>, PeakDetectionError> {
    if !parameters.min_magnitude.is_finite() || parameters.min_magnitude < 0.0 {
        return Err(PeakDetectionError::InvalidMinimumMagnitude);
    }
    if !parameters.min_frequency_hz.is_finite()
        || parameters.min_frequency_hz < 0.0
        || !parameters.max_frequency_hz.is_finite()
        || parameters.max_frequency_hz < 0.0
    {
        return Err(PeakDetectionError::InvalidFrequencyBounds);
    }
    if parameters.min_frequency_hz > parameters.max_frequency_hz {
        return Err(PeakDetectionError::ReversedFrequencyBounds);
    }
    if frame.sample_rate_hz == 0 {
        return Err(PeakDetectionError::InvalidSampleRate);
    }
    if frame.fft_size < 2 {
        return Err(PeakDetectionError::InvalidFftSize);
    }

    let expected_bin_count = frame.fft_size / 2 + 1;
    if frame.bins.len() != expected_bin_count {
        return Err(PeakDetectionError::InvalidBinCount {
            actual: frame.bins.len(),
            expected: expected_bin_count,
        });
    }

    let magnitudes: Vec<f32> = frame
        .bins
        .iter()
        .enumerate()
        .map(|(index, bin)| {
            if !bin.re.is_finite() || !bin.im.is_finite() {
                return Err(PeakDetectionError::NonFiniteBin(index));
            }
            let magnitude = bin.norm();
            if !magnitude.is_finite() {
                return Err(PeakDetectionError::NonFiniteMagnitude(index));
            }
            Ok(magnitude)
        })
        .collect::<Result<_, _>>()?;

    let frequency_per_bin = frame.sample_rate_hz as f32 / frame.fft_size as f32;
    let mut peaks = Vec::new();
    for (bin_index, &magnitude) in magnitudes.iter().enumerate() {
        let frequency_hz = bin_index as f32 * frequency_per_bin;
        if frequency_hz < parameters.min_frequency_hz
            || frequency_hz > parameters.max_frequency_hz
            || magnitude <= parameters.min_magnitude
        {
            continue;
        }

        let exceeds_left = bin_index == 0 || magnitude > magnitudes[bin_index - 1];
        let exceeds_right =
            bin_index + 1 == magnitudes.len() || magnitude > magnitudes[bin_index + 1];
        if exceeds_left && exceeds_right {
            peaks.push(DetectedPeak {
                bin_index,
                frequency_hz,
                magnitude,
                phase_radians: frame.bins[bin_index].arg(),
            });
        }
    }

    Ok(peaks)
}

/// Reuse this engine across analyses to reuse rustfft's cached plans and scratch allocation.
pub struct AnalysisEngine {
    planner: FftPlanner<f32>,
    scratch: Vec<Complex<f32>>,
}

impl Default for AnalysisEngine {
    fn default() -> Self {
        Self {
            planner: FftPlanner::new(),
            scratch: Vec::new(),
        }
    }
}

impl AnalysisEngine {
    pub fn generate_frames(
        &mut self,
        audio: &AudioBuffer,
        parameters: AnalysisParameters,
    ) -> Result<Vec<AnalysisFrame>, AnalysisEngineError> {
        if audio.sample_rate_hz == 0 {
            return Err(AnalysisEngineError::InvalidSampleRate);
        }
        if parameters.fft_size < 2 {
            return Err(AnalysisEngineError::InvalidFftSize);
        }
        if parameters.hop_size == 0 {
            return Err(AnalysisEngineError::InvalidHopSize);
        }

        let frame_count = complete_frame_count(
            audio.samples.len(),
            parameters.fft_size,
            parameters.hop_size,
        );
        if frame_count == 0 {
            return Ok(Vec::new());
        }

        let fft = self.planner.plan_fft_forward(parameters.fft_size);
        let window = window_weights(parameters.fft_size, parameters.window_function);
        self.scratch
            .resize(parameters.fft_size, Complex::new(0.0, 0.0));

        let bin_count = parameters.fft_size / 2 + 1;
        let mut frames = Vec::with_capacity(frame_count);
        for frame_index in 0..frame_count {
            let sample_offset = frame_index * parameters.hop_size;
            for (index, (&sample, &weight)) in audio.samples
                [sample_offset..sample_offset + parameters.fft_size]
                .iter()
                .zip(&window)
                .enumerate()
            {
                self.scratch[index] = Complex::new(sample * weight, 0.0);
            }
            fft.process(&mut self.scratch);

            frames.push(AnalysisFrame {
                frame_index: frame_index as u64,
                timestamp_seconds: sample_offset as f64 / f64::from(audio.sample_rate_hz),
                sample_offset: sample_offset as u64,
                bins: self.scratch[..bin_count].to_vec(),
                fft_size: parameters.fft_size,
                hop_size: parameters.hop_size,
                sample_rate_hz: audio.sample_rate_hz,
            });
        }

        Ok(frames)
    }
}

fn complete_frame_count(sample_count: usize, fft_size: usize, hop_size: usize) -> usize {
    if sample_count < fft_size {
        0
    } else {
        1 + (sample_count - fft_size) / hop_size
    }
}

fn window_weights(size: usize, window_function: WindowFunction) -> Vec<f32> {
    match window_function {
        WindowFunction::Hann => (0..size)
            .map(|index| 0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / size as f32).cos())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hann_window_uses_periodic_convention() {
        let weights = window_weights(4, WindowFunction::Hann);
        let expected = [0.0, 0.5, 1.0, 0.5];
        for (actual, expected) in weights.iter().zip(expected) {
            assert!((actual - expected).abs() < 1e-6);
        }
    }
}
