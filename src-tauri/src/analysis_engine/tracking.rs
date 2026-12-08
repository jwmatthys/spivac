use super::{AnalysisFrame, DetectedPeak};
use crate::domain::{InvalidId, TrackId};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackingParameters {
    pub max_frequency_deviation_hz: f32,
}

impl Default for TrackingParameters {
    fn default() -> Self {
        Self {
            max_frequency_deviation_hz: 50.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackObservation {
    pub frame_index: u64,
    pub timestamp_seconds: f64,
    pub frequency_hz: f32,
    pub magnitude: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: TrackId,
    pub start_frame_index: u64,
    pub end_frame_index: u64,
    pub observations: Vec<TrackObservation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackingResult {
    pub tracks: Vec<Track>,
    pub assignment_count: usize,
}

#[derive(Debug, Error)]
pub enum TrackingError {
    #[error("maximum frequency deviation must be finite and non-negative")]
    InvalidFrequencyDeviation,
    #[error("received {peak_frame_count} peak frames for {frame_count} analysis frames")]
    FrameCountMismatch {
        frame_count: usize,
        peak_frame_count: usize,
    },
    #[error("analysis frame indices must be strictly increasing")]
    NonIncreasingFrameIndex,
    #[error("analysis frame {frame_index} has invalid FFT metadata")]
    InvalidFrameMetadata { frame_index: u64 },
    #[error("analysis frame timestamp is invalid or precedes the prior frame")]
    InvalidFrameTimestamp,
    #[error("frame {frame_index} contains an invalid peak at position {peak_index}")]
    InvalidPeak { frame_index: u64, peak_index: usize },
    #[error("assignment matrix size overflow")]
    AssignmentSizeOverflow,
    #[error("deterministic track identifier space exhausted")]
    TrackIdExhausted,
    #[error("failed to construct deterministic track identifier")]
    InvalidTrackId(#[from] InvalidId),
}

/// Link peaks only between consecutive analysis frames; unmatched peaks start new tracks.
///
/// The returned IDs are deterministic within this result and should not be treated
/// as identities across reanalysis. A frame-index gap, an empty frame, or an
/// inadmissible match ends the prior track without gap filling or resurrection.
pub fn track_peaks(
    frames: &[AnalysisFrame],
    peaks_per_frame: &[Vec<DetectedPeak>],
    parameters: TrackingParameters,
) -> Result<TrackingResult, TrackingError> {
    if !parameters.max_frequency_deviation_hz.is_finite()
        || parameters.max_frequency_deviation_hz < 0.0
    {
        return Err(TrackingError::InvalidFrequencyDeviation);
    }
    if frames.len() != peaks_per_frame.len() {
        return Err(TrackingError::FrameCountMismatch {
            frame_count: frames.len(),
            peak_frame_count: peaks_per_frame.len(),
        });
    }

    let mut tracks = Vec::new();
    let mut active_track_indices = Vec::new();
    let mut assignment_count = 0;
    let mut next_track_number = 0_u64;
    let mut previous_frame_index = None;
    let mut previous_timestamp = None;

    for (frame, peaks) in frames.iter().zip(peaks_per_frame) {
        if frame.fft_size < 2
            || frame.sample_rate_hz == 0
            || frame.bins.len() != frame.fft_size / 2 + 1
        {
            return Err(TrackingError::InvalidFrameMetadata {
                frame_index: frame.frame_index,
            });
        }
        if previous_frame_index.is_some_and(|previous| frame.frame_index <= previous) {
            return Err(TrackingError::NonIncreasingFrameIndex);
        }
        if !frame.timestamp_seconds.is_finite()
            || frame.timestamp_seconds < 0.0
            || previous_timestamp.is_some_and(|previous| frame.timestamp_seconds < previous)
        {
            return Err(TrackingError::InvalidFrameTimestamp);
        }

        if previous_frame_index
            .is_some_and(|previous| frame.frame_index.checked_sub(previous) != Some(1))
        {
            active_track_indices.clear();
        }

        for (peak_index, peak) in peaks.iter().enumerate() {
            if !peak.frequency_hz.is_finite()
                || peak.frequency_hz < 0.0
                || !peak.magnitude.is_finite()
                || peak.magnitude < 0.0
                || peak.bin_index > frame.fft_size / 2
            {
                return Err(TrackingError::InvalidPeak {
                    frame_index: frame.frame_index,
                    peak_index,
                });
            }
        }

        let mut ordered_peak_indices: Vec<usize> = (0..peaks.len()).collect();
        ordered_peak_indices.sort_by(|&left, &right| {
            peaks[left]
                .frequency_hz
                .total_cmp(&peaks[right].frequency_hz)
                .then_with(|| peaks[left].bin_index.cmp(&peaks[right].bin_index))
                .then_with(|| peaks[left].magnitude.total_cmp(&peaks[right].magnitude))
        });

        let track_count = active_track_indices.len();
        let peak_count = ordered_peak_indices.len();
        let mut matched_peaks = vec![false; peak_count];
        let next_active_capacity = track_count
            .checked_add(peak_count)
            .ok_or(TrackingError::AssignmentSizeOverflow)?;
        let mut next_active_track_indices = Vec::with_capacity(next_active_capacity);

        if track_count > 0 && peak_count > 0 {
            let costs = assignment_costs(
                &tracks,
                &active_track_indices,
                peaks,
                &ordered_peak_indices,
                parameters.max_frequency_deviation_hz,
            )?;
            let assignment = hungarian_assignment(&costs);

            for (track_position, &peak_position) in assignment.iter().enumerate().take(track_count)
            {
                if peak_position >= peak_count {
                    continue;
                }

                let track_index = active_track_indices[track_position];
                let peak_index = ordered_peak_indices[peak_position];
                let peak = &peaks[peak_index];
                let last_observation = tracks[track_index]
                    .observations
                    .last()
                    .expect("active tracks always contain an observation");
                if (f64::from(last_observation.frequency_hz) - f64::from(peak.frequency_hz)).abs()
                    > f64::from(parameters.max_frequency_deviation_hz)
                {
                    continue;
                }

                append_observation(&mut tracks[track_index], frame, peak);
                matched_peaks[peak_position] = true;
                next_active_track_indices.push(track_index);
                assignment_count += 1;
            }
        }

        for (peak_position, &peak_index) in ordered_peak_indices.iter().enumerate() {
            if matched_peaks[peak_position] {
                continue;
            }

            let peak = &peaks[peak_index];
            let id = TrackId::new(format!("track_{next_track_number:016}"))?;
            next_track_number = next_track_number
                .checked_add(1)
                .ok_or(TrackingError::TrackIdExhausted)?;
            tracks.push(Track {
                id,
                start_frame_index: frame.frame_index,
                end_frame_index: frame.frame_index,
                observations: vec![TrackObservation {
                    frame_index: frame.frame_index,
                    timestamp_seconds: frame.timestamp_seconds,
                    frequency_hz: peak.frequency_hz,
                    magnitude: peak.magnitude,
                }],
            });
            next_active_track_indices.push(tracks.len() - 1);
        }

        active_track_indices = next_active_track_indices;
        previous_frame_index = Some(frame.frame_index);
        previous_timestamp = Some(frame.timestamp_seconds);
    }

    Ok(TrackingResult {
        tracks,
        assignment_count,
    })
}

fn append_observation(track: &mut Track, frame: &AnalysisFrame, peak: &DetectedPeak) {
    track.end_frame_index = frame.frame_index;
    track.observations.push(TrackObservation {
        frame_index: frame.frame_index,
        timestamp_seconds: frame.timestamp_seconds,
        frequency_hz: peak.frequency_hz,
        magnitude: peak.magnitude,
    });
}

fn assignment_costs(
    tracks: &[Track],
    active_track_indices: &[usize],
    peaks: &[DetectedPeak],
    ordered_peak_indices: &[usize],
    max_frequency_deviation_hz: f32,
) -> Result<Vec<Vec<f64>>, TrackingError> {
    let track_count = active_track_indices.len();
    let peak_count = ordered_peak_indices.len();
    let size = track_count
        .checked_add(peak_count)
        .ok_or(TrackingError::AssignmentSizeOverflow)?;
    let unmatched_cost = f64::from(max_frequency_deviation_hz) + 1.0;
    let invalid_match_cost = unmatched_cost * 4.0 + 1.0;
    let mut costs = vec![vec![0.0; size]; size];

    for (track_position, &track_index) in active_track_indices.iter().enumerate() {
        let last_frequency = tracks[track_index]
            .observations
            .last()
            .expect("active tracks always contain an observation")
            .frequency_hz;
        for (peak_position, &peak_index) in ordered_peak_indices.iter().enumerate() {
            let distance =
                (f64::from(last_frequency) - f64::from(peaks[peak_index].frequency_hz)).abs();
            costs[track_position][peak_position] =
                if distance <= f64::from(max_frequency_deviation_hz) {
                    distance
                } else {
                    invalid_match_cost
                };
        }
        for cost in costs[track_position].iter_mut().skip(peak_count) {
            *cost = unmatched_cost;
        }
    }

    for row in costs.iter_mut().skip(track_count) {
        for cost in row.iter_mut().take(peak_count) {
            *cost = unmatched_cost;
        }
    }

    Ok(costs)
}

pub(crate) fn hungarian_assignment(costs: &[Vec<f64>]) -> Vec<usize> {
    let size = costs.len();
    let mut row_potentials = vec![0.0; size + 1];
    let mut column_potentials = vec![0.0; size + 1];
    let mut matched_row_for_column = vec![0; size + 1];
    let mut predecessor_column = vec![0; size + 1];

    for row in 1..=size {
        matched_row_for_column[0] = row;
        let mut current_column = 0;
        let mut minimum_reduced_cost = vec![f64::INFINITY; size + 1];
        let mut used_columns = vec![false; size + 1];

        loop {
            used_columns[current_column] = true;
            let current_row = matched_row_for_column[current_column];
            let mut delta = f64::INFINITY;
            let mut next_column = 0;

            for column in 1..=size {
                if used_columns[column] {
                    continue;
                }
                let reduced_cost = costs[current_row - 1][column - 1]
                    - row_potentials[current_row]
                    - column_potentials[column];
                if reduced_cost < minimum_reduced_cost[column] {
                    minimum_reduced_cost[column] = reduced_cost;
                    predecessor_column[column] = current_column;
                }
                if minimum_reduced_cost[column] < delta {
                    delta = minimum_reduced_cost[column];
                    next_column = column;
                }
            }

            for column in 0..=size {
                if used_columns[column] {
                    row_potentials[matched_row_for_column[column]] += delta;
                    column_potentials[column] -= delta;
                } else {
                    minimum_reduced_cost[column] -= delta;
                }
            }

            current_column = next_column;
            if matched_row_for_column[current_column] == 0 {
                break;
            }
        }

        loop {
            let previous_column = predecessor_column[current_column];
            matched_row_for_column[current_column] = matched_row_for_column[previous_column];
            current_column = previous_column;
            if current_column == 0 {
                break;
            }
        }
    }

    let mut assigned_column_for_row = vec![0; size];
    for column in 1..=size {
        assigned_column_for_row[matched_row_for_column[column] - 1] = column - 1;
    }
    assigned_column_for_row
}
