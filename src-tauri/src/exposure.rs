use crate::domain::MaterialKind;
use crate::evaluation::{ComputedObservation, ComputedView};
use std::collections::BTreeSet;

/// Static observations have individual identities; temporal exposure uses tracks only.
pub fn observation_key(
    observation: &ComputedObservation,
    source_kind: MaterialKind,
) -> Option<String> {
    let value = &observation.observation;
    if source_kind == MaterialKind::Static {
        return Some(format!(
            "observation:{}:{}",
            observation.analysis_id, value.id
        ));
    }
    value
        .track_id
        .as_ref()
        .map(|track| format!("track:{}:{}", observation.analysis_id, track))
}

/// Rank eligible observations independently in each frame, retaining original order.
pub fn ranks(
    view: &ComputedView,
    source_kind: MaterialKind,
) -> Result<Vec<Vec<Option<usize>>>, String> {
    if !matches!(source_kind, MaterialKind::Static | MaterialKind::Temporal)
        || !matches!(view.kind, MaterialKind::Static | MaterialKind::Temporal)
    {
        return Err("material cannot be ranked for exposure".into());
    }
    if view.kind == MaterialKind::Static && view.frames.len() > 1 {
        return Err("static material must contain at most one frame".into());
    }
    if view
        .frames
        .iter()
        .any(|frame| !frame.timestamp_seconds.is_finite() || frame.timestamp_seconds < 0.0)
        || view
            .frames
            .windows(2)
            .any(|pair| pair[0].timestamp_seconds > pair[1].timestamp_seconds)
    {
        return Err("material frame times are invalid or out of order".into());
    }
    view.frames
        .iter()
        .map(|frame| {
            let mut keys = BTreeSet::new();
            let mut eligible = Vec::new();
            for (index, observation) in frame.observations.iter().enumerate() {
                let value = &observation.observation;
                if !value.amplitude.is_finite()
                    || value.amplitude < 0.0
                    || !value.frequency_hz.is_finite()
                    || value.frequency_hz <= 0.0
                {
                    return Err("material has an invalid spectral observation".into());
                }
                if let Some(key) = observation_key(observation, source_kind) {
                    if !keys.insert(key.clone()) {
                        return Err(
                            "material has duplicate exposure identities in one frame".into()
                        );
                    }
                    eligible.push((index, key));
                }
            }
            eligible.sort_by(|(left, left_key), (right, right_key)| {
                let left_value = &frame.observations[*left].observation;
                let right_value = &frame.observations[*right].observation;
                right_value
                    .amplitude
                    .total_cmp(&left_value.amplitude)
                    .then_with(|| left_value.frequency_hz.total_cmp(&right_value.frequency_hz))
                    .then_with(|| left_key.cmp(right_key))
            });
            let mut ranks = vec![None; frame.observations.len()];
            for (rank, (index, _)) in eligible.into_iter().enumerate() {
                ranks[index] = Some(rank);
            }
            Ok(ranks)
        })
        .collect()
}

pub fn maximum(ranks: &[Vec<Option<usize>>]) -> usize {
    ranks
        .iter()
        .map(|frame| frame.iter().flatten().count())
        .max()
        .unwrap_or(0)
}

pub fn validate_count(view: &ComputedView, count: usize) -> Result<(), String> {
    let maximum = maximum(&ranks(view, view.kind)?);
    if view.kind == MaterialKind::Temporal && maximum == 0 {
        return Err("material has no tracked trajectories to audition".into());
    }
    if count > maximum || (count == 0 && maximum > 0) {
        return Err("invalid harmonic exposure count".into());
    }
    Ok(())
}

/// Filter the evaluated source or its frozen frame using the same frame-local ranking.
pub fn filter(
    view: &ComputedView,
    source_kind: MaterialKind,
    count: usize,
) -> Result<ComputedView, String> {
    let ranks = ranks(view, source_kind)?;
    let mut filtered = view.clone();
    for (frame, frame_ranks) in filtered.frames.iter_mut().zip(ranks) {
        let mut rank_iter = frame_ranks.into_iter();
        frame
            .observations
            .retain(|_| rank_iter.next().flatten().is_some_and(|rank| rank < count));
    }
    Ok(filtered)
}
