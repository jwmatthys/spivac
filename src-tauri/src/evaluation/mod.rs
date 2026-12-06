use crate::analysis::{AnalysisError, AnalysisStore};
use crate::domain::*;
use crate::graph::{GraphError, TransformationGraph};
use crate::session::{SessionError, Validate};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedObservation {
    pub analysis_id: AnalysisId,
    pub observation: Observation,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedFrame {
    pub frame_index: u64,
    pub timestamp_seconds: f64,
    pub observations: Vec<ComputedObservation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedView {
    pub kind: MaterialKind,
    pub frames: Vec<ComputedFrame>,
}

#[derive(Debug, Error)]
pub enum EvaluationError {
    #[error("graph error: {0}")]
    Graph(#[from] GraphError),
    #[error("analysis error: {0}")]
    Analysis(#[from] AnalysisError),
    #[error("session validation error: {0}")]
    Session(#[from] SessionError),
    #[error("evaluation failed: {0}")]
    Invalid(String),
}

pub struct Evaluator<'a> {
    graph: TransformationGraph,
    selections: &'a [Selection],
    analyses: BTreeMap<AnalysisId, AnalysisStore>,
    cache: BTreeMap<NodeId, Arc<ComputedView>>,
}

impl<'a> Evaluator<'a> {
    pub fn new(
        session: &'a Session,
        analyses: BTreeMap<AnalysisId, AnalysisStore>,
    ) -> Result<Self, EvaluationError> {
        session.validate()?;
        let graph = TransformationGraph::new(&session.nodes)?;
        graph.validate(&session.analyses, &session.selections)?;
        for (id, store) in &analyses {
            if !session
                .analyses
                .iter()
                .any(|analysis| &analysis.id == id && analysis == store.metadata())
            {
                return Err(EvaluationError::Invalid(format!(
                    "analysis store {id} does not match the session"
                )));
            }
        }
        Ok(Self {
            graph,
            selections: &session.selections,
            analyses,
            cache: BTreeMap::new(),
        })
    }

    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    pub fn evaluate(&mut self, target: &NodeId) -> Result<Arc<ComputedView>, EvaluationError> {
        if self.graph.get(target).is_none() {
            return Err(EvaluationError::Invalid(format!(
                "missing target node {target}"
            )));
        }
        let mut needed = BTreeSet::new();
        let mut pending = vec![target.clone()];
        while let Some(id) = pending.pop() {
            if needed.insert(id.clone()) {
                let node = self
                    .graph
                    .get(&id)
                    .ok_or_else(|| EvaluationError::Invalid(format!("missing node {id}")))?;
                pending.extend(node.inputs.iter().cloned());
            }
        }
        for id in self.graph.topological_order()? {
            if !needed.contains(&id) || self.cache.contains_key(&id) {
                continue;
            }
            let node = self
                .graph
                .get(&id)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {id}")))?
                .clone();
            let result = match &node.operation {
                Transformation::Source { analysis_id, .. } => {
                    let store = self.analyses.get_mut(analysis_id).ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
                    })?;
                    store.verify_all()?;
                    let mut frames = Vec::new();
                    for index in 0..store.metadata().chunks.len() {
                        for frame in store.chunk(index)?.iter() {
                            frames.push(ComputedFrame {
                                frame_index: frame.frame_index,
                                timestamp_seconds: frame.timestamp_seconds,
                                observations: frame
                                    .observations
                                    .iter()
                                    .cloned()
                                    .map(|observation| ComputedObservation {
                                        analysis_id: analysis_id.clone(),
                                        observation,
                                    })
                                    .collect(),
                            });
                        }
                        store.clear_cache();
                    }
                    ComputedView {
                        kind: MaterialKind::Temporal,
                        frames,
                    }
                }
                _ => {
                    let input_id = node.inputs.first().ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing input for {id}"))
                    })?;
                    let input = self.cache.get(input_id).ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing evaluated input {input_id}"))
                    })?;
                    if !node.enabled {
                        (**input).clone()
                    } else {
                        match &node.operation {
                            Transformation::Freeze {
                                requested_seconds,
                                resolved_frame_index,
                                resolved_seconds,
                                ..
                            } => {
                                let first = input.frames.first().ok_or_else(|| {
                                    EvaluationError::Invalid(
                                        "cannot freeze an empty analysis".into(),
                                    )
                                })?;
                                let last = input.frames.last().ok_or_else(|| {
                                    EvaluationError::Invalid(
                                        "cannot freeze an empty analysis".into(),
                                    )
                                })?;
                                if *requested_seconds < first.timestamp_seconds
                                    || *requested_seconds > last.timestamp_seconds
                                {
                                    return Err(EvaluationError::Invalid(
                                        "freeze time outside analysis".into(),
                                    ));
                                }
                                let frame = input
                                    .frames
                                    .iter()
                                    .min_by(|a, b| {
                                        (a.timestamp_seconds - requested_seconds)
                                            .abs()
                                            .total_cmp(
                                                &(b.timestamp_seconds - requested_seconds).abs(),
                                            )
                                            .then_with(|| {
                                                a.timestamp_seconds.total_cmp(&b.timestamp_seconds)
                                            })
                                            .then_with(|| a.frame_index.cmp(&b.frame_index))
                                    })
                                    .ok_or_else(|| {
                                        EvaluationError::Invalid(
                                            "cannot freeze an empty analysis".into(),
                                        )
                                    })?;
                                if frame.frame_index != *resolved_frame_index
                                    || frame.timestamp_seconds != *resolved_seconds
                                {
                                    return Err(EvaluationError::Invalid(
                                        "freeze resolution does not match input".into(),
                                    ));
                                }
                                ComputedView {
                                    kind: MaterialKind::Static,
                                    frames: vec![frame.clone()],
                                }
                            }
                            Transformation::Source { .. } => {
                                return Err(EvaluationError::Invalid(
                                    "unexpected source node".into(),
                                ))
                            }
                            operation => self.apply(input_id, input, operation)?,
                        }
                    }
                }
            };
            self.cache.insert(id, Arc::new(result));
        }
        self.cache
            .get(target)
            .cloned()
            .ok_or_else(|| EvaluationError::Invalid(format!("target {target} was not evaluated")))
    }

    fn apply(
        &self,
        input_id: &NodeId,
        input: &ComputedView,
        operation: &Transformation,
    ) -> Result<ComputedView, EvaluationError> {
        let selection_id = match operation {
            Transformation::Transpose { selection_id, .. }
            | Transformation::Gain { selection_id, .. }
            | Transformation::Quantize { selection_id, .. } => selection_id.as_ref(),
            Transformation::Filter { selection_id, .. }
            | Transformation::SetFrequency { selection_id, .. }
            | Transformation::SetAmplitude { selection_id, .. } => Some(selection_id),
            _ => return Err(EvaluationError::Invalid("unexpected operation".into())),
        };
        let selection = selection_id
            .map(|id| {
                self.selections
                    .iter()
                    .find(|selection| &selection.id == id)
                    .ok_or_else(|| EvaluationError::Invalid(format!("missing selection {id}")))
            })
            .transpose()?;
        if let Some(selection) = selection {
            let mut cursor = Some(input_id);
            let mut found = false;
            while let Some(id) = cursor {
                if id == &selection.anchor_node_id {
                    found = true;
                    break;
                }
                cursor = self.graph.get(id).and_then(|node| node.inputs.first());
            }
            if !found {
                return Err(EvaluationError::Invalid(format!(
                    "selection {} anchor is not an input ancestor",
                    selection.id
                )));
            }
            if let SelectionDefinition::Captured { members, .. } = &selection.definition {
                for member in members {
                    if !input.frames.iter().any(|frame| {
                        frame
                            .observations
                            .iter()
                            .any(|observation| matches_member(member, observation))
                    }) {
                        return Err(EvaluationError::Invalid(format!(
                            "selection {} has an unresolved member",
                            selection.id
                        )));
                    }
                }
            }
        }
        let mut result = input.clone();
        for frame in &mut result.frames {
            let selected = match selection {
                Some(selection) => selected_indices(selection, frame)?,
                None => (0..frame.observations.len()).collect(),
            };
            if let Transformation::Filter { mode, .. } = operation {
                let mut index = 0usize;
                frame.observations.retain(|_| {
                    let selected_here = selected.contains(&index);
                    index += 1;
                    match mode {
                        FilterMode::KeepSelected => selected_here,
                        FilterMode::RemoveSelected => !selected_here,
                    }
                });
                continue;
            }
            for index in selected {
                let observation = &mut frame.observations[index].observation;
                match operation {
                    Transformation::Transpose { unit, amount, .. } => {
                        observation.frequency_hz = match unit {
                            TransposeUnit::Hertz => observation.frequency_hz + amount,
                            TransposeUnit::Ratio => observation.frequency_hz * amount,
                            TransposeUnit::Semitones => {
                                observation.frequency_hz * 2.0_f64.powf(amount / 12.0)
                            }
                            TransposeUnit::Cents => {
                                observation.frequency_hz * 2.0_f64.powf(amount / 1200.0)
                            }
                        };
                    }
                    Transformation::Gain { multiplier, .. } => observation.amplitude *= multiplier,
                    Transformation::Quantize {
                        base_hz,
                        period_ratio,
                        degrees_cents,
                        ..
                    } => {
                        observation.frequency_hz = quantize(
                            observation.frequency_hz,
                            *base_hz,
                            *period_ratio,
                            degrees_cents,
                        )?;
                    }
                    Transformation::SetFrequency { frequency_hz, .. } => {
                        observation.frequency_hz = *frequency_hz
                    }
                    Transformation::SetAmplitude { amplitude, .. } => {
                        observation.amplitude = *amplitude
                    }
                    _ => return Err(EvaluationError::Invalid("unexpected transform".into())),
                }
                if !observation.frequency_hz.is_finite()
                    || observation.frequency_hz <= 0.0
                    || !observation.amplitude.is_finite()
                    || observation.amplitude < 0.0
                {
                    return Err(EvaluationError::Invalid(
                        "transform produced invalid frequency or amplitude".into(),
                    ));
                }
            }
        }
        Ok(result)
    }
}

fn matches_member(member: &ElementRef, observation: &ComputedObservation) -> bool {
    match member {
        ElementRef::Observation {
            analysis_id,
            observation_id,
            ..
        } => {
            &observation.analysis_id == analysis_id && &observation.observation.id == observation_id
        }
        ElementRef::Track {
            analysis_id,
            track_id,
            ..
        } => {
            &observation.analysis_id == analysis_id
                && observation.observation.track_id.as_ref() == Some(track_id)
        }
    }
}

fn selected_indices(
    selection: &Selection,
    frame: &ComputedFrame,
) -> Result<BTreeSet<usize>, EvaluationError> {
    let mut selected = BTreeSet::new();
    match &selection.definition {
        SelectionDefinition::Captured { members, .. } => {
            for (index, observation) in frame.observations.iter().enumerate() {
                if members
                    .iter()
                    .any(|member| matches_member(member, observation))
                {
                    selected.insert(index);
                }
            }
        }
        SelectionDefinition::Live { rule, .. } => {
            if let SelectionRule::TopN { count, .. } = rule {
                let mut indices: Vec<_> = (0..frame.observations.len()).collect();
                indices.sort_by(|&a, &b| {
                    let a = &frame.observations[a];
                    let b = &frame.observations[b];
                    b.observation
                        .amplitude
                        .total_cmp(&a.observation.amplitude)
                        .then_with(|| a.analysis_id.cmp(&b.analysis_id))
                        .then_with(|| a.observation.id.cmp(&b.observation.id))
                });
                let take = usize::try_from((*count).min(indices.len() as u64)).map_err(|_| {
                    EvaluationError::Invalid("selection count exceeds platform limits".into())
                })?;
                selected.extend(indices.into_iter().take(take));
            } else {
                for (index, observation) in frame.observations.iter().enumerate() {
                    let frequency = observation.observation.frequency_hz;
                    let matches = match rule {
                        SelectionRule::FrequencyRange { min_hz, max_hz, .. } => {
                            frequency >= *min_hz && frequency <= *max_hz
                        }
                        SelectionRule::TimeRange {
                            start_seconds,
                            end_seconds,
                            ..
                        } => {
                            frame.timestamp_seconds >= *start_seconds
                                && frame.timestamp_seconds <= *end_seconds
                        }
                        SelectionRule::PaintedRegion { vertices, .. } => {
                            point_in_polygon([frame.timestamp_seconds, frequency], vertices)
                        }
                        SelectionRule::HarmonicParity {
                            fundamental_hz,
                            parity,
                            max_deviation_cents,
                            ..
                        } => {
                            let ratio = frequency / fundamental_hz;
                            if !ratio.is_finite() || ratio > 9_007_199_254_740_991.0 {
                                return Err(EvaluationError::Invalid(
                                    "harmonic number exceeds the exact numeric range".into(),
                                ));
                            }
                            let low = ratio.floor().max(1.0);
                            let high = (low + 1.0).max(1.0);
                            let low_distance =
                                (frequency.log2() - (fundamental_hz * low).log2()).abs();
                            let high_distance =
                                (frequency.log2() - (fundamental_hz * high).log2()).abs();
                            let harmonic = if low_distance <= high_distance {
                                low
                            } else {
                                high
                            };
                            let odd = harmonic % 2.0 == 1.0;
                            (odd == (*parity == HarmonicParity::Odd))
                                && 1200.0 * low_distance.min(high_distance) <= *max_deviation_cents
                        }
                        SelectionRule::TopN { .. } => {
                            return Err(EvaluationError::Invalid("unexpected top-N rule".into()))
                        }
                    };
                    if matches {
                        selected.insert(index);
                    }
                }
            }
        }
    }
    Ok(selected)
}

fn point_in_polygon(point: [f64; 2], vertices: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for (a, b) in vertices
        .iter()
        .zip(vertices.iter().cycle().skip(1))
        .take(vertices.len())
    {
        let cross = (point[0] - a[0]) * (b[1] - a[1]) - (point[1] - a[1]) * (b[0] - a[0]);
        if cross == 0.0
            && point[0] >= a[0].min(b[0])
            && point[0] <= a[0].max(b[0])
            && point[1] >= a[1].min(b[1])
            && point[1] <= a[1].max(b[1])
        {
            return true;
        }
        if (a[1] > point[1]) != (b[1] > point[1])
            && point[0] < (b[0] - a[0]) * (point[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

fn quantize(
    frequency: f64,
    base: f64,
    period: f64,
    degrees: &[f64],
) -> Result<f64, EvaluationError> {
    let log_frequency = frequency.log2();
    let log_base = base.log2();
    let log_period = period.log2();
    let mut best: Option<(f64, f64)> = None;
    for degree in degrees {
        let degree_log = degree / 1200.0;
        let nearest_period = ((log_frequency - log_base - degree_log) / log_period).floor();
        for k in [nearest_period, nearest_period + 1.0] {
            let candidate_log = log_base + k * log_period + degree_log;
            let distance = (log_frequency - candidate_log).abs();
            if best.is_none_or(|(best_distance, best_log)| {
                distance < best_distance || (distance == best_distance && candidate_log < best_log)
            }) {
                best = Some((distance, candidate_log));
            }
        }
    }
    let result = best
        .map(|(_, log)| 2.0_f64.powf(log))
        .ok_or_else(|| EvaluationError::Invalid("empty quantization scale".into()))?;
    if result.is_finite() && result > 0.0 {
        Ok(result)
    } else {
        Err(EvaluationError::Invalid(
            "quantization produced an invalid frequency".into(),
        ))
    }
}

#[cfg(test)]
mod tests;
