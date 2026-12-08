use super::{
    AnalysisFrame as EngineAnalysisFrame, AnalysisParameters, DetectedPeak,
    PeakDetectionParameters, Track, TrackingParameters, WindowFunction,
};
use crate::domain::{
    valid_integer, Analysis as DomainAnalysis, AnalysisFrame, AnalysisId, AnalysisTiming, Backend,
    ChunkDescriptor, FrameReference, Observation, ObservationId, SourceId, TrackId,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisConversionParameters {
    pub analysis_id: AnalysisId,
    pub source_id: SourceId,
    pub sample_rate_hz: u32,
    pub analysis_parameters: AnalysisParameters,
    pub peak_detection_parameters: PeakDetectionParameters,
    pub tracking_parameters: TrackingParameters,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersistableAnalysis {
    pub analysis: DomainAnalysis,
    pub assets: BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Error)]
pub enum AnalysisConversionError {
    #[error("analysis conversion parameters are invalid")]
    InvalidParameters,
    #[error("received {peak_frame_count} peak frames for {frame_count} analysis frames")]
    FrameCountMismatch {
        frame_count: usize,
        peak_frame_count: usize,
    },
    #[error("analysis frame {frame_index} is invalid or out of order")]
    InvalidFrame { frame_index: u64 },
    #[error("analysis frame count exceeds the session format's exact integer range")]
    FrameCountOutOfRange,
    #[error("frame {frame_index} contains an invalid peak at bin {bin_index}")]
    InvalidPeak { frame_index: u64, bin_index: usize },
    #[error("track {track_id} is invalid: {reason}")]
    InvalidTrack {
        track_id: TrackId,
        reason: &'static str,
    },
    #[error("peak at frame {frame_index}, bin {bin_index} has no tracked observation")]
    UntrackedPeak { frame_index: u64, bin_index: usize },
    #[error("track {track_id} has an observation at frame {frame_index} without a peak")]
    TrackObservationWithoutPeak { frame_index: u64, track_id: TrackId },
    #[error("duplicate observation identifier for frame {frame_index}, bin {bin_index}")]
    DuplicateObservationId { frame_index: u64, bin_index: usize },
    #[error("analysis JSONL chunk exceeds the session size limit")]
    ChunkTooLarge,
    #[error("invalid domain identifier: {0}")]
    InvalidId(#[from] crate::domain::InvalidId),
    #[error("cannot serialize analysis frames: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convert engine frames, peaks, and tracks into the existing SPIVAC analysis
/// metadata and its JSONL chunk asset. No detection or tracking is performed.
pub fn convert_to_persistable_analysis(
    parameters: AnalysisConversionParameters,
    frames: &[EngineAnalysisFrame],
    peaks_per_frame: &[Vec<DetectedPeak>],
    tracks: &[Track],
) -> Result<PersistableAnalysis, AnalysisConversionError> {
    validate_parameters(&parameters)?;
    if frames.len() != peaks_per_frame.len() {
        return Err(AnalysisConversionError::FrameCountMismatch {
            frame_count: frames.len(),
            peak_frame_count: peaks_per_frame.len(),
        });
    }

    let frame_count = u64::try_from(frames.len())
        .ok()
        .filter(|&count| valid_integer(count))
        .ok_or(AnalysisConversionError::FrameCountOutOfRange)?;
    validate_frames(&parameters, frames)?;
    validate_peaks(&parameters, frames, peaks_per_frame)?;
    let track_observations = validate_tracks(frames, tracks)?;
    let domain_frames = convert_frames(frames, peaks_per_frame, track_observations)?;
    let (chunks, assets) = encode_chunks(&parameters.analysis_id, &domain_frames)?;
    let analysis_parameters = analysis_parameter_values(&parameters);

    let analysis = DomainAnalysis {
        id: parameters.analysis_id,
        source_id: parameters.source_id,
        backend: Backend {
            id: "spivac.analysis_engine".into(),
            version: "1".into(),
            extensions: BTreeMap::new(),
        },
        parameters: analysis_parameters,
        amplitude_convention: "unnormalized_fft_magnitude".into(),
        timing: AnalysisTiming {
            sample_rate_hz: u64::from(parameters.sample_rate_hz),
            frame_reference: FrameReference::Start,
            source_offset_seconds: Some(0.0),
            extensions: BTreeMap::new(),
        },
        frame_count,
        track_ids: tracks.iter().map(|track| track.id.clone()).collect(),
        chunks,
        extensions: BTreeMap::new(),
    };

    Ok(PersistableAnalysis { analysis, assets })
}

fn validate_parameters(
    parameters: &AnalysisConversionParameters,
) -> Result<(), AnalysisConversionError> {
    let peak = parameters.peak_detection_parameters;
    let tracking = parameters.tracking_parameters;
    if parameters.sample_rate_hz == 0
        || parameters.analysis_parameters.fft_size < 2
        || parameters.analysis_parameters.hop_size == 0
        || !peak.min_magnitude.is_finite()
        || peak.min_magnitude < 0.0
        || !peak.min_frequency_hz.is_finite()
        || peak.min_frequency_hz < 0.0
        || !peak.max_frequency_hz.is_finite()
        || peak.max_frequency_hz < peak.min_frequency_hz
        || !tracking.max_frequency_deviation_hz.is_finite()
        || tracking.max_frequency_deviation_hz < 0.0
    {
        return Err(AnalysisConversionError::InvalidParameters);
    }
    Ok(())
}

fn validate_frames(
    parameters: &AnalysisConversionParameters,
    frames: &[EngineAnalysisFrame],
) -> Result<(), AnalysisConversionError> {
    let mut previous_timestamp = None;
    let expected_bins = parameters.analysis_parameters.fft_size / 2 + 1;
    for (index, frame) in frames.iter().enumerate() {
        let expected_index =
            u64::try_from(index).map_err(|_| AnalysisConversionError::FrameCountOutOfRange)?;
        if frame.frame_index != expected_index
            || frame.sample_rate_hz != parameters.sample_rate_hz
            || frame.fft_size != parameters.analysis_parameters.fft_size
            || frame.hop_size != parameters.analysis_parameters.hop_size
            || frame.bins.len() != expected_bins
            || !valid_integer(frame.sample_offset)
            || !frame.timestamp_seconds.is_finite()
            || frame.timestamp_seconds < 0.0
            || previous_timestamp.is_some_and(|timestamp| frame.timestamp_seconds < timestamp)
        {
            return Err(AnalysisConversionError::InvalidFrame {
                frame_index: frame.frame_index,
            });
        }
        previous_timestamp = Some(frame.timestamp_seconds);
    }
    Ok(())
}

fn validate_peaks(
    parameters: &AnalysisConversionParameters,
    frames: &[EngineAnalysisFrame],
    peaks_per_frame: &[Vec<DetectedPeak>],
) -> Result<(), AnalysisConversionError> {
    let nyquist_hz = parameters.sample_rate_hz as f32 / 2.0;
    let max_bin = parameters.analysis_parameters.fft_size / 2;
    for (frame, peaks) in frames.iter().zip(peaks_per_frame) {
        for peak in peaks {
            if !peak.frequency_hz.is_finite()
                || peak.frequency_hz <= 0.0
                || peak.frequency_hz > nyquist_hz
                || !peak.magnitude.is_finite()
                || peak.magnitude < 0.0
                || !peak.phase_radians.is_finite()
                || peak.bin_index > max_bin
            {
                return Err(AnalysisConversionError::InvalidPeak {
                    frame_index: frame.frame_index,
                    bin_index: peak.bin_index,
                });
            }
        }
    }
    Ok(())
}

type PeakKey = (u64, u32, u32);
type TrackObservations = BTreeMap<PeakKey, VecDeque<TrackId>>;
type EncodedChunks = (Vec<ChunkDescriptor>, BTreeMap<String, Vec<u8>>);

fn validate_tracks(
    frames: &[EngineAnalysisFrame],
    tracks: &[Track],
) -> Result<TrackObservations, AnalysisConversionError> {
    let mut track_ids = BTreeSet::new();
    let mut observations_by_peak: TrackObservations = BTreeMap::new();

    for track in tracks {
        if track.observations.is_empty()
            || track.start_frame_index != track.observations[0].frame_index
            || track.end_frame_index
                != track
                    .observations
                    .last()
                    .expect("non-empty track observations")
                    .frame_index
            || !track_ids.insert(track.id.clone())
        {
            return Err(invalid_track(
                track,
                "empty, duplicate, or inconsistent frame range",
            ));
        }

        let mut previous_frame = None;
        for observation in &track.observations {
            let frame_index = usize::try_from(observation.frame_index)
                .ok()
                .filter(|&index| index < frames.len())
                .ok_or_else(|| invalid_track(track, "observation frame is missing"))?;
            let frame = &frames[frame_index];
            if frame.frame_index != observation.frame_index
                || frame.timestamp_seconds != observation.timestamp_seconds
                || !observation.frequency_hz.is_finite()
                || observation.frequency_hz <= 0.0
                || !observation.magnitude.is_finite()
                || observation.magnitude < 0.0
                || previous_frame.is_some_and(|previous| {
                    observation.frame_index.checked_sub(previous) != Some(1)
                })
            {
                return Err(invalid_track(
                    track,
                    "invalid or nonconsecutive observation",
                ));
            }

            let key = (
                observation.frame_index,
                observation.frequency_hz.to_bits(),
                observation.magnitude.to_bits(),
            );
            observations_by_peak
                .entry(key)
                .or_default()
                .push_back(track.id.clone());
            previous_frame = Some(observation.frame_index);
        }
    }

    Ok(observations_by_peak)
}

fn invalid_track(track: &Track, reason: &'static str) -> AnalysisConversionError {
    AnalysisConversionError::InvalidTrack {
        track_id: track.id.clone(),
        reason,
    }
}

fn convert_frames(
    frames: &[EngineAnalysisFrame],
    peaks_per_frame: &[Vec<DetectedPeak>],
    mut track_observations: TrackObservations,
) -> Result<Vec<AnalysisFrame>, AnalysisConversionError> {
    let mut domain_frames = Vec::with_capacity(frames.len());
    for (frame, peaks) in frames.iter().zip(peaks_per_frame) {
        let mut ordered_peaks: Vec<&DetectedPeak> = peaks.iter().collect();
        ordered_peaks.sort_by(|left, right| {
            left.frequency_hz
                .total_cmp(&right.frequency_hz)
                .then_with(|| left.bin_index.cmp(&right.bin_index))
        });

        let mut observations = Vec::with_capacity(ordered_peaks.len());
        let mut frame_track_ids = BTreeSet::new();
        let mut observation_ids = BTreeSet::new();
        for peak in ordered_peaks {
            let key = (
                frame.frame_index,
                peak.frequency_hz.to_bits(),
                peak.magnitude.to_bits(),
            );
            let track_id = track_observations
                .get_mut(&key)
                .and_then(VecDeque::pop_front)
                .ok_or(AnalysisConversionError::UntrackedPeak {
                    frame_index: frame.frame_index,
                    bin_index: peak.bin_index,
                })?;
            if track_observations.get(&key).is_some_and(VecDeque::is_empty) {
                track_observations.remove(&key);
            }
            if !frame_track_ids.insert(track_id.clone()) {
                return Err(AnalysisConversionError::InvalidPeak {
                    frame_index: frame.frame_index,
                    bin_index: peak.bin_index,
                });
            }

            let observation_id =
                ObservationId::new(format!("obs_{}_{}", frame.frame_index, peak.bin_index))?;
            if !observation_ids.insert(observation_id.clone()) {
                return Err(AnalysisConversionError::DuplicateObservationId {
                    frame_index: frame.frame_index,
                    bin_index: peak.bin_index,
                });
            }
            observations.push(Observation {
                id: observation_id,
                frequency_hz: f64::from(peak.frequency_hz),
                amplitude: f64::from(peak.magnitude),
                phase_radians: Some(f64::from(peak.phase_radians)),
                track_id: Some(track_id),
                extensions: BTreeMap::new(),
            });
        }
        domain_frames.push(AnalysisFrame {
            frame_index: frame.frame_index,
            sample_index: frame.sample_offset,
            timestamp_seconds: frame.timestamp_seconds,
            observations,
            extensions: BTreeMap::new(),
        });
    }

    if let Some(((frame_index, _, _), track_id)) = track_observations
        .iter()
        .find_map(|(key, track_ids)| track_ids.front().map(|track_id| (key, track_id)))
    {
        return Err(AnalysisConversionError::TrackObservationWithoutPeak {
            frame_index: *frame_index,
            track_id: track_id.clone(),
        });
    }
    Ok(domain_frames)
}

fn analysis_parameter_values(parameters: &AnalysisConversionParameters) -> BTreeMap<String, Value> {
    let window = match parameters.analysis_parameters.window_function {
        WindowFunction::Hann => "hann_periodic",
    };
    BTreeMap::from([
        (
            "fft_size".into(),
            json!(parameters.analysis_parameters.fft_size),
        ),
        (
            "hop_size".into(),
            json!(parameters.analysis_parameters.hop_size),
        ),
        ("window_function".into(), json!(window)),
        (
            "peak_min_magnitude".into(),
            json!(parameters.peak_detection_parameters.min_magnitude),
        ),
        (
            "peak_min_frequency_hz".into(),
            json!(parameters.peak_detection_parameters.min_frequency_hz),
        ),
        (
            "peak_max_frequency_hz".into(),
            json!(parameters.peak_detection_parameters.max_frequency_hz),
        ),
        (
            "tracking_max_frequency_deviation_hz".into(),
            json!(parameters.tracking_parameters.max_frequency_deviation_hz),
        ),
    ])
}

fn encode_chunks(
    analysis_id: &AnalysisId,
    frames: &[AnalysisFrame],
) -> Result<EncodedChunks, AnalysisConversionError> {
    if frames.is_empty() {
        return Ok((Vec::new(), BTreeMap::new()));
    }

    let mut bytes = Vec::new();
    for frame in frames {
        bytes.extend(serde_json::to_vec(frame)?);
        bytes.push(b'\n');
        if bytes.len() as u64 > crate::session::MAX_ANALYSIS_CHUNK_BYTES {
            return Err(AnalysisConversionError::ChunkTooLarge);
        }
    }

    let path = format!("analyses/{analysis_id}/chunk-0.jsonl");
    let frame_count =
        u64::try_from(frames.len()).map_err(|_| AnalysisConversionError::FrameCountOutOfRange)?;
    let descriptor = ChunkDescriptor {
        path: path.clone(),
        first_frame: 0,
        frame_count,
        byte_length: bytes.len() as u64,
        sha256: hex_digest(&bytes),
        extensions: BTreeMap::new(),
    };
    Ok((vec![descriptor], BTreeMap::from([(path, bytes)])))
}

fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}
