use crate::analysis::{AnalysisError, AnalysisStore};
use crate::analysis_engine::PersistableAnalysis;
use crate::domain::*;
use crate::graph::{GraphError, TransformationGraph};
use crate::session::{SessionError, Validate};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use thiserror::Error;

mod cache;
pub use cache::{CacheStats, EvaluationCache};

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
    #[error("cache lock is poisoned")]
    CachePoisoned,
    #[error("cannot serialize evaluation dependencies: {0}")]
    CacheKey(#[from] serde_json::Error),
}

pub struct Evaluator<'a> {
    graph: TransformationGraph,
    session: &'a Session,
    selections: &'a [Selection],
    analyses: BTreeMap<AnalysisId, AnalysisStore>,
    cache: EvaluationCache,
}

impl<'a> Evaluator<'a> {
    pub fn new(
        session: &'a Session,
        analyses: BTreeMap<AnalysisId, AnalysisStore>,
    ) -> Result<Self, EvaluationError> {
        Self::with_cache(session, analyses, EvaluationCache::default())
    }

    pub fn with_cache(
        session: &'a Session,
        analyses: BTreeMap<AnalysisId, AnalysisStore>,
        cache: EvaluationCache,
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
            session,
            selections: &session.selections,
            analyses,
            cache,
        })
    }

    pub fn clear_cache(&mut self) -> Result<(), EvaluationError> {
        self.cache.clear()?;
        for store in self.analyses.values_mut() {
            store.clear_cache();
        }
        Ok(())
    }

    fn cache_key(
        &self,
        target: &NodeId,
        scope: Option<(u64, u64)>,
    ) -> Result<Vec<u8>, EvaluationError> {
        let mut path = Vec::new();
        let mut current = target;
        loop {
            let node = self
                .graph
                .get(current)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {current}")))?;
            let selection = operation_selection(&node.operation)
                .map(|id| {
                    self.selections
                        .iter()
                        .find(|selection| &selection.id == id)
                        .ok_or_else(|| EvaluationError::Invalid(format!("missing selection {id}")))
                })
                .transpose()?;
            let analysis = if let Transformation::Source { analysis_id, .. } = &node.operation {
                let store = self.analyses.get(analysis_id).ok_or_else(|| {
                    EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
                })?;
                let archive_identity = store.cache_identity();
                let analysis = store.metadata();
                let source = self
                    .session
                    .sources
                    .iter()
                    .find(|source| source.id == analysis.source_id)
                    .ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing source {}", analysis.source_id))
                    })?;
                Some((analysis, source, archive_identity))
            } else {
                None
            };
            path.push(serde_json::to_vec(&(node, selection, analysis))?);
            match node.inputs.first() {
                Some(input) => current = input,
                None => break,
            }
        }
        path.reverse();
        let mut key = b"spivac-evaluation-v1".to_vec();
        match scope {
            None => key.push(0),
            Some((start, end)) => {
                key.push(1);
                key.extend_from_slice(&start.to_le_bytes());
                key.extend_from_slice(&end.to_le_bytes());
            }
        }
        for part in path {
            key.extend_from_slice(&(part.len() as u64).to_le_bytes());
            key.extend_from_slice(&part);
        }
        Ok(key)
    }

    pub fn evaluate(&mut self, target: &NodeId) -> Result<Arc<ComputedView>, EvaluationError> {
        let target_node = self
            .graph
            .get(target)
            .ok_or_else(|| EvaluationError::Invalid(format!("missing target node {target}")))?;
        if matches!(
            &target_node.operation,
            Transformation::CreateSpectralMorph { .. }
        ) {
            return Err(EvaluationError::Invalid(
                "spectral morph nodes must be materialized with create_spectral_morph".into(),
            ));
        }
        if matches!(
            &target_node.operation,
            Transformation::CreateCorrespondence { .. } | Transformation::CreateRegionMatch { .. }
        ) {
            return Err(EvaluationError::Invalid(
                "relationship nodes require their typed evaluation method".into(),
            ));
        }
        let request_key = self.cache_key(target, None)?;
        let mut needed = BTreeSet::new();
        let mut results = BTreeMap::new();
        let mut pending = vec![target.clone()];
        while let Some(id) = pending.pop() {
            if needed.insert(id.clone()) {
                if let Some(result) = self.cache.get(&self.cache_key(&id, None)?)? {
                    results.insert(id, result);
                    continue;
                }
                let node = self
                    .graph
                    .get(&id)
                    .ok_or_else(|| EvaluationError::Invalid(format!("missing node {id}")))?;
                if !matches!(node.operation, Transformation::Freeze { .. }) {
                    pending.extend(node.inputs.iter().cloned());
                }
            }
        }
        for id in self.graph.topological_order()? {
            if !needed.contains(&id) || results.contains_key(&id) {
                continue;
            }
            let node = self
                .graph
                .get(&id)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {id}")))?
                .clone();
            let cache_key = self.cache_key(&id, None)?;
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
                Transformation::Freeze {
                    requested_seconds,
                    resolved_frame_index,
                    resolved_seconds,
                    ..
                } => {
                    let input_id = node.inputs.first().ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing input for {id}"))
                    })?;
                    let count = self.temporal_frame_count(input_id)?;
                    if *resolved_frame_index >= count {
                        return Err(EvaluationError::Invalid(
                            "freeze frame outside analysis".into(),
                        ));
                    }
                    let start = resolved_frame_index.saturating_sub(1);
                    let end = resolved_frame_index.saturating_add(2).min(count);
                    let input = self.evaluate_frames(input_id, start, end)?;
                    let frame = input
                        .frames
                        .iter()
                        .find(|frame| frame.frame_index == *resolved_frame_index)
                        .ok_or_else(|| {
                            EvaluationError::Invalid("resolved freeze frame missing".into())
                        })?;
                    if (*resolved_frame_index == 0 && *requested_seconds < frame.timestamp_seconds)
                        || (*resolved_frame_index + 1 == count
                            && *requested_seconds > frame.timestamp_seconds)
                        || input
                            .frames
                            .windows(2)
                            .any(|pair| pair[0].timestamp_seconds > pair[1].timestamp_seconds)
                    {
                        return Err(EvaluationError::Invalid(
                            "freeze time outside analysis or timestamps out of order".into(),
                        ));
                    }
                    let mut candidates = input.frames.clone();
                    // A run of equal timestamps can extend beyond the immediate
                    // neighbor. Find the next distinct time before resolving.
                    if *requested_seconds > frame.timestamp_seconds {
                        let mut next = end;
                        while candidates
                            .last()
                            .is_some_and(|last| last.timestamp_seconds == frame.timestamp_seconds)
                            && next < count
                        {
                            let more = self.evaluate_frames(input_id, next, next + 1)?;
                            let next_frame = more.frames.first().ok_or_else(|| {
                                EvaluationError::Invalid("missing freeze neighbor".into())
                            })?;
                            if next_frame.timestamp_seconds < frame.timestamp_seconds {
                                return Err(EvaluationError::Invalid(
                                    "freeze timestamps out of order".into(),
                                ));
                            }
                            candidates.push(next_frame.clone());
                            next += 1;
                        }
                        if candidates
                            .last()
                            .is_some_and(|last| last.timestamp_seconds == frame.timestamp_seconds)
                        {
                            return Err(EvaluationError::Invalid(
                                "freeze time outside analysis".into(),
                            ));
                        }
                    }
                    let nearest = candidates
                        .iter()
                        .min_by(|a, b| {
                            (a.timestamp_seconds - requested_seconds)
                                .abs()
                                .total_cmp(&(b.timestamp_seconds - requested_seconds).abs())
                                .then_with(|| a.timestamp_seconds.total_cmp(&b.timestamp_seconds))
                                .then_with(|| a.frame_index.cmp(&b.frame_index))
                        })
                        .ok_or_else(|| {
                            EvaluationError::Invalid("cannot freeze an empty analysis".into())
                        })?;
                    if nearest.frame_index != *resolved_frame_index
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
                _ => {
                    let input_id = node.inputs.first().ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing input for {id}"))
                    })?;
                    let input = results.get(input_id).ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing evaluated input {input_id}"))
                    })?;
                    if !node.enabled {
                        (**input).clone()
                    } else {
                        self.apply(input_id, input, &node.operation, true)?
                    }
                }
            };
            let result = Arc::new(result);
            if self.cache_key(&id, None)? != cache_key
                || self.cache_key(target, None)? != request_key
            {
                return Err(EvaluationError::Invalid(
                    "analysis archive changed during evaluation".into(),
                ));
            }
            self.cache.insert(cache_key, Arc::clone(&result))?;
            results.insert(id, result);
        }
        if self.cache_key(target, None)? != request_key {
            return Err(EvaluationError::Invalid(
                "analysis archive changed during evaluation".into(),
            ));
        }
        results
            .get(target)
            .cloned()
            .ok_or_else(|| EvaluationError::Invalid(format!("target {target} was not evaluated")))
    }

    /// Evaluate an enabled CreateCorrespondence graph node into a persisted relation record.
    pub fn evaluate_correspondence(
        &mut self,
        target: &NodeId,
    ) -> Result<CorrespondenceSet, EvaluationError> {
        let node = self
            .graph
            .get(target)
            .ok_or_else(|| EvaluationError::Invalid(format!("missing target node {target}")))?
            .clone();
        let (correspondence_set_id, max_mean_frequency_difference_hz, max_duration_ratio) =
            match &node.operation {
                Transformation::CreateCorrespondence {
                    correspondence_set_id,
                    max_mean_frequency_difference_hz,
                    max_duration_ratio,
                    ..
                } if node.enabled => (
                    correspondence_set_id.clone(),
                    *max_mean_frequency_difference_hz,
                    *max_duration_ratio,
                ),
                Transformation::CreateCorrespondence { .. } => {
                    return Err(EvaluationError::Invalid(
                        "cannot evaluate a disabled correspondence node".into(),
                    ));
                }
                _ => {
                    return Err(EvaluationError::Invalid(
                        "target node is not a correspondence operation".into(),
                    ));
                }
            };
        let source_node_id = node.inputs.first().cloned().ok_or_else(|| {
            EvaluationError::Invalid("correspondence node has no source input".into())
        })?;
        let target_node_id = node.inputs.get(1).cloned().ok_or_else(|| {
            EvaluationError::Invalid("correspondence node has no target input".into())
        })?;
        let source_analysis_id = match &self
            .graph
            .get(&source_node_id)
            .ok_or_else(|| EvaluationError::Invalid("missing source graph input".into()))?
            .operation
        {
            Transformation::Source { analysis_id, .. } => analysis_id.clone(),
            _ => {
                return Err(EvaluationError::Invalid(
                    "correspondence source input must be an analysis source".into(),
                ));
            }
        };
        let target_analysis_id = match &self
            .graph
            .get(&target_node_id)
            .ok_or_else(|| EvaluationError::Invalid("missing target graph input".into()))?
            .operation
        {
            Transformation::Source { analysis_id, .. } => analysis_id.clone(),
            _ => {
                return Err(EvaluationError::Invalid(
                    "correspondence target input must be an analysis source".into(),
                ));
            }
        };
        if source_analysis_id == target_analysis_id {
            return Err(EvaluationError::Invalid(
                "cannot create track correspondence within one analysis".into(),
            ));
        }

        let source_view = self.evaluate(&source_node_id)?;
        let target_view = self.evaluate(&target_node_id)?;
        let source_tracks = track_statistics(&source_view, &source_analysis_id)?;
        let target_tracks = track_statistics(&target_view, &target_analysis_id)?;
        let assignments = assign_correspondence_tracks(
            &source_tracks,
            &target_tracks,
            max_mean_frequency_difference_hz,
            max_duration_ratio,
        )?;
        let matches = assignments
            .into_iter()
            .map(|(source_track_id, target_track_id, cost)| TrackMatch {
                source_track_id,
                target_track_id,
                confidence_score: (1.0 - cost / 3.0).clamp(0.0, 1.0),
                extensions: BTreeMap::new(),
            })
            .collect();

        Ok(CorrespondenceSet {
            id: correspondence_set_id,
            correspondence: TrackCorrespondence {
                source_analysis_id,
                target_analysis_id,
                matches,
                extensions: BTreeMap::new(),
            },
            max_mean_frequency_difference_hz,
            max_duration_ratio,
            extensions: BTreeMap::new(),
        })
    }

    /// Evaluate an enabled CreateRegionMatch node using its persisted correspondence set.
    pub fn evaluate_region_match(
        &mut self,
        target: &NodeId,
    ) -> Result<RegionMatch, EvaluationError> {
        let node = self
            .graph
            .get(target)
            .ok_or_else(|| EvaluationError::Invalid(format!("missing target node {target}")))?
            .clone();
        let (region_match_id, correspondence_set_id) = match &node.operation {
            Transformation::CreateRegionMatch {
                region_match_id,
                correspondence_set_id,
                ..
            } if node.enabled => (region_match_id.clone(), correspondence_set_id.clone()),
            Transformation::CreateRegionMatch { .. } => {
                return Err(EvaluationError::Invalid(
                    "cannot evaluate a disabled region match node".into(),
                ));
            }
            _ => {
                return Err(EvaluationError::Invalid(
                    "target node is not a region match operation".into(),
                ));
            }
        };
        let source_node_id =
            node.inputs.first().cloned().ok_or_else(|| {
                EvaluationError::Invalid("region match has no source input".into())
            })?;
        let target_node_id =
            node.inputs.get(1).cloned().ok_or_else(|| {
                EvaluationError::Invalid("region match has no target input".into())
            })?;
        let source_analysis_id = match &self
            .graph
            .get(&source_node_id)
            .ok_or_else(|| EvaluationError::Invalid("missing source graph input".into()))?
            .operation
        {
            Transformation::Source { analysis_id, .. } => analysis_id.clone(),
            _ => {
                return Err(EvaluationError::Invalid(
                    "region match source input must be an analysis source".into(),
                ));
            }
        };
        let target_analysis_id = match &self
            .graph
            .get(&target_node_id)
            .ok_or_else(|| EvaluationError::Invalid("missing target graph input".into()))?
            .operation
        {
            Transformation::Source { analysis_id, .. } => analysis_id.clone(),
            _ => {
                return Err(EvaluationError::Invalid(
                    "region match target input must be an analysis source".into(),
                ));
            }
        };
        let correspondence_set = self
            .session
            .correspondence_sets
            .iter()
            .find(|set| set.id == correspondence_set_id)
            .cloned()
            .ok_or_else(|| {
                EvaluationError::Invalid(format!(
                    "missing correspondence set {correspondence_set_id}"
                ))
            })?;
        if correspondence_set.correspondence.source_analysis_id != source_analysis_id
            || correspondence_set.correspondence.target_analysis_id != target_analysis_id
        {
            return Err(EvaluationError::Invalid(
                "correspondence set references different analyses".into(),
            ));
        }

        let source_analysis = self
            .session
            .analyses
            .iter()
            .find(|analysis| analysis.id == source_analysis_id)
            .ok_or_else(|| {
                EvaluationError::Invalid(format!("missing analysis {source_analysis_id}"))
            })?;
        let target_analysis = self
            .session
            .analyses
            .iter()
            .find(|analysis| analysis.id == target_analysis_id)
            .ok_or_else(|| {
                EvaluationError::Invalid(format!("missing analysis {target_analysis_id}"))
            })?;
        let source_track_count = u64::try_from(source_analysis.track_ids.len())
            .map_err(|_| EvaluationError::Invalid("source track count overflow".into()))?;
        let target_track_count = u64::try_from(target_analysis.track_ids.len())
            .map_err(|_| EvaluationError::Invalid("target track count overflow".into()))?;
        let source_view = self.evaluate(&source_node_id)?;
        let target_view = self.evaluate(&target_node_id)?;
        let source_tracks = track_statistics(&source_view, &source_analysis_id)?;
        let target_tracks = track_statistics(&target_view, &target_analysis_id)?;

        let mut frequency_difference_sum = 0.0;
        let mut duration_ratio_sum = 0.0;
        let mut matched_duration_seconds = 0.0;
        let mut matched_observation_count = 0_u64;
        let mut track_correspondences =
            Vec::with_capacity(correspondence_set.correspondence.matches.len());
        for matched in &correspondence_set.correspondence.matches {
            let source_statistics =
                source_tracks.get(&matched.source_track_id).ok_or_else(|| {
                    EvaluationError::Invalid(format!(
                        "source track {} has no observations",
                        matched.source_track_id
                    ))
                })?;
            let target_statistics =
                target_tracks.get(&matched.target_track_id).ok_or_else(|| {
                    EvaluationError::Invalid(format!(
                        "target track {} has no observations",
                        matched.target_track_id
                    ))
                })?;
            let frequency_difference =
                (source_statistics.mean_frequency_hz - target_statistics.mean_frequency_hz).abs();
            let source_duration = source_statistics.duration_seconds();
            let target_duration = target_statistics.duration_seconds();
            let duration_ratio = match (source_duration, target_duration) {
                (0.0, 0.0) => 1.0,
                (0.0, _) | (_, 0.0) => {
                    return Err(EvaluationError::Invalid(
                        "matched tracks have an undefined duration ratio".into(),
                    ));
                }
                _ => (source_duration / target_duration).max(target_duration / source_duration),
            };
            frequency_difference_sum += frequency_difference;
            duration_ratio_sum += duration_ratio;
            matched_duration_seconds += source_duration.min(target_duration);
            let matched_observations = u64::try_from(source_statistics.count)
                .ok()
                .and_then(|source_count| {
                    u64::try_from(target_statistics.count)
                        .ok()
                        .and_then(|target_count| source_count.checked_add(target_count))
                })
                .and_then(|count| matched_observation_count.checked_add(count))
                .ok_or_else(|| {
                    EvaluationError::Invalid("matched observation count overflow".into())
                })?;
            matched_observation_count = matched_observations;
            if !frequency_difference_sum.is_finite()
                || !duration_ratio.is_finite()
                || !duration_ratio_sum.is_finite()
                || !matched_duration_seconds.is_finite()
            {
                return Err(EvaluationError::Invalid(
                    "region match statistics exceed the finite numeric range".into(),
                ));
            }
            track_correspondences.push(TrackCorrespondenceRef {
                source_track_id: matched.source_track_id.clone(),
                target_track_id: matched.target_track_id.clone(),
                extensions: BTreeMap::new(),
            });
        }
        let matched_track_count = u64::try_from(track_correspondences.len())
            .map_err(|_| EvaluationError::Invalid("matched track count overflow".into()))?;
        let unmatched_source_track_count = source_track_count
            .checked_sub(matched_track_count)
            .ok_or_else(|| {
                EvaluationError::Invalid("matched tracks exceed source track count".into())
            })?;
        let unmatched_target_track_count = target_track_count
            .checked_sub(matched_track_count)
            .ok_or_else(|| {
                EvaluationError::Invalid("matched tracks exceed target track count".into())
            })?;
        let average_frequency_difference_hz = (matched_track_count > 0)
            .then(|| frequency_difference_sum / matched_track_count as f64);
        let average_duration_ratio =
            (matched_track_count > 0).then(|| duration_ratio_sum / matched_track_count as f64);

        Ok(RegionMatch {
            id: region_match_id,
            source_analysis_id,
            target_analysis_id,
            correspondence_set_id,
            track_correspondences,
            matched_track_count,
            unmatched_source_track_count,
            unmatched_target_track_count,
            statistics: RegionMatchStatistics {
                average_frequency_difference_hz,
                average_duration_ratio,
                matched_duration_seconds,
                matched_observation_count,
                extensions: BTreeMap::new(),
            },
            extensions: BTreeMap::new(),
        })
    }

    /// Materialize an enabled ExtractRegion node as a standalone persisted analysis.
    pub fn extract_region(
        &mut self,
        target: &NodeId,
        analysis_id: AnalysisId,
    ) -> Result<PersistableAnalysis, EvaluationError> {
        let node = self
            .graph
            .get(target)
            .ok_or_else(|| EvaluationError::Invalid(format!("missing target node {target}")))?;
        let (time_start_seconds, time_end_seconds, min_frequency_hz, max_frequency_hz) =
            match &node.operation {
                Transformation::ExtractRegion {
                    time_start_seconds,
                    time_end_seconds,
                    min_frequency_hz,
                    max_frequency_hz,
                    ..
                } if node.enabled => (
                    *time_start_seconds,
                    *time_end_seconds,
                    *min_frequency_hz,
                    *max_frequency_hz,
                ),
                Transformation::ExtractRegion { .. } => {
                    return Err(EvaluationError::Invalid(
                        "cannot materialize a disabled region extraction".into(),
                    ));
                }
                _ => {
                    return Err(EvaluationError::Invalid(
                        "target node is not a region extraction".into(),
                    ));
                }
            };
        let requested_id = analysis_id.as_str();
        let existing_ids = std::iter::once(self.session.session.id.as_str())
            .chain(self.session.sources.iter().map(|object| object.id.as_str()))
            .chain(
                self.session
                    .analyses
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(self.session.nodes.iter().map(|object| object.id.as_str()))
            .chain(
                self.session
                    .selections
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .layer_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .project_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .workspace_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .commands
                    .iter()
                    .map(|object| object.id.as_str()),
            );
        if existing_ids.into_iter().any(|id| id == requested_id) {
            return Err(EvaluationError::Invalid(format!(
                "object ID {analysis_id} already exists"
            )));
        }
        let source_node_id = node.inputs.first().cloned().ok_or_else(|| {
            EvaluationError::Invalid("region extraction has no source node".into())
        })?;

        let source_analysis_id = self.source_analysis_id(target)?;
        let source_analysis = self
            .analyses
            .get(&source_analysis_id)
            .ok_or_else(|| {
                EvaluationError::Invalid(format!("missing analysis store {source_analysis_id}"))
            })?
            .metadata()
            .clone();
        let view = self.evaluate(target)?;
        let store = self.analyses.get_mut(&source_analysis_id).ok_or_else(|| {
            EvaluationError::Invalid(format!("missing analysis store {source_analysis_id}"))
        })?;
        let mut frames = Vec::with_capacity(view.frames.len());
        let mut track_ids = BTreeSet::new();
        for (index, computed_frame) in view.frames.iter().enumerate() {
            let source_frame = store.frame(computed_frame.frame_index)?;
            let frame_index = u64::try_from(index)
                .ok()
                .filter(|&value| valid_integer(value))
                .ok_or_else(|| {
                    EvaluationError::Invalid("extracted frame count exceeds format limit".into())
                })?;
            let mut observations = Vec::with_capacity(computed_frame.observations.len());
            for computed_observation in &computed_frame.observations {
                if computed_observation.analysis_id != source_analysis_id {
                    return Err(EvaluationError::Invalid(
                        "region extraction contains observations from multiple analyses".into(),
                    ));
                }
                if let Some(track_id) = &computed_observation.observation.track_id {
                    track_ids.insert(track_id.clone());
                }
                observations.push(computed_observation.observation.clone());
            }
            frames.push(AnalysisFrame {
                frame_index,
                sample_index: source_frame.sample_index,
                timestamp_seconds: source_frame.timestamp_seconds,
                observations,
                extensions: source_frame.extensions,
            });
        }
        let frame_count = u64::try_from(frames.len())
            .ok()
            .filter(|&value| valid_integer(value))
            .ok_or_else(|| {
                EvaluationError::Invalid("extracted frame count exceeds format limit".into())
            })?;
        let EncodedAnalysis { chunks, assets } = encode_analysis_frames(&analysis_id, &frames)?;
        let mut parameters = source_analysis.parameters.clone();
        parameters.insert(
            "region_extraction".into(),
            serde_json::json!({
                "source_analysis_id": source_analysis_id,
                "source_node_id": source_node_id,
                "time_start_seconds": time_start_seconds,
                "time_end_seconds": time_end_seconds,
                "min_frequency_hz": min_frequency_hz,
                "max_frequency_hz": max_frequency_hz,
            }),
        );
        let analysis = Analysis {
            id: analysis_id,
            source_id: source_analysis.source_id,
            backend: Backend {
                id: "spivac.region_extraction".into(),
                version: "1".into(),
                extensions: BTreeMap::new(),
            },
            parameters,
            amplitude_convention: source_analysis.amplitude_convention,
            timing: source_analysis.timing,
            frame_count,
            track_ids: track_ids.into_iter().collect(),
            chunks,
            extensions: source_analysis.extensions,
        };
        Ok(PersistableAnalysis { analysis, assets })
    }

    /// Materialize an enabled CreateSpectralMorph node as a standalone analysis.
    pub fn create_spectral_morph(
        &mut self,
        target: &NodeId,
        analysis_id: AnalysisId,
    ) -> Result<PersistableAnalysis, EvaluationError> {
        let node = self
            .graph
            .get(target)
            .ok_or_else(|| EvaluationError::Invalid(format!("missing target node {target}")))?
            .clone();
        let (region_match_id, morph_amount) = match &node.operation {
            Transformation::CreateSpectralMorph {
                region_match_id,
                morph_amount,
                ..
            } if node.enabled => (region_match_id.clone(), *morph_amount),
            Transformation::CreateSpectralMorph { .. } => {
                return Err(EvaluationError::Invalid(
                    "cannot materialize a disabled spectral morph".into(),
                ));
            }
            _ => {
                return Err(EvaluationError::Invalid(
                    "target node is not a spectral morph operation".into(),
                ));
            }
        };
        let source_node_id = node.inputs.first().cloned().ok_or_else(|| {
            EvaluationError::Invalid("spectral morph has no source analysis input".into())
        })?;
        let target_node_id = node.inputs.get(1).cloned().ok_or_else(|| {
            EvaluationError::Invalid("spectral morph has no target analysis input".into())
        })?;
        let source_analysis_id = self.source_analysis_id(&source_node_id)?;
        let target_analysis_id = self.source_analysis_id(&target_node_id)?;
        if source_analysis_id == target_analysis_id {
            return Err(EvaluationError::Invalid(
                "cannot morph an analysis with itself".into(),
            ));
        }
        let region_match = self
            .session
            .region_matches
            .iter()
            .find(|region_match| region_match.id == region_match_id)
            .cloned()
            .ok_or_else(|| {
                EvaluationError::Invalid(format!("missing region match {region_match_id}"))
            })?;
        if region_match.source_analysis_id != source_analysis_id
            || region_match.target_analysis_id != target_analysis_id
        {
            return Err(EvaluationError::Invalid(
                "region match references different analyses".into(),
            ));
        }
        if !morph_amount.is_finite() || !(0.0..=1.0).contains(&morph_amount) {
            return Err(EvaluationError::Invalid(
                "morph amount must be finite and in [0, 1]".into(),
            ));
        }

        let source_analysis = self.analysis_metadata(&source_analysis_id)?.clone();
        let target_analysis = self.analysis_metadata(&target_analysis_id)?.clone();
        if source_analysis.amplitude_convention != target_analysis.amplitude_convention {
            return Err(EvaluationError::Invalid(
                "cannot interpolate analyses with different amplitude conventions".into(),
            ));
        }
        if source_analysis.timing.sample_rate_hz == 0
            || !valid_integer(source_analysis.timing.sample_rate_hz)
        {
            return Err(EvaluationError::Invalid(
                "source analysis has an invalid sample rate".into(),
            ));
        }
        let requested_id = analysis_id.as_str();
        let existing_ids = std::iter::once(self.session.session.id.as_str())
            .chain(self.session.sources.iter().map(|object| object.id.as_str()))
            .chain(
                self.session
                    .analyses
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(self.session.nodes.iter().map(|object| object.id.as_str()))
            .chain(
                self.session
                    .selections
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .layer_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .project_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .workspace_revisions
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .commands
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .correspondence_sets
                    .iter()
                    .map(|object| object.id.as_str()),
            )
            .chain(
                self.session
                    .region_matches
                    .iter()
                    .map(|object| object.id.as_str()),
            );
        if existing_ids.into_iter().any(|id| id == requested_id) {
            return Err(EvaluationError::Invalid(format!(
                "object ID {analysis_id} already exists"
            )));
        }

        let source_view = self.evaluate(&source_node_id)?;
        let target_view = self.evaluate(&target_node_id)?;
        let source_samples = track_samples(&source_view, &source_analysis_id)?;
        let target_samples = track_samples(&target_view, &target_analysis_id)?;
        let source_track_ids: BTreeSet<_> = source_analysis.track_ids.iter().cloned().collect();
        let target_track_ids: BTreeSet<_> = target_analysis.track_ids.iter().cloned().collect();
        let forbidden_track_ids = source_track_ids
            .union(&target_track_ids)
            .cloned()
            .collect::<BTreeSet<_>>();
        let source_observation_ids = observation_ids(&source_view);
        let target_observation_ids = observation_ids(&target_view);
        let forbidden_observation_ids = source_observation_ids
            .union(&target_observation_ids)
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut used_track_ids = BTreeSet::new();
        let mut next_track_index = 0_u64;
        let mut source_track_map = BTreeMap::new();
        let mut target_track_map = BTreeMap::new();
        let mut matched_source_ids = BTreeSet::new();
        let mut matched_target_ids = BTreeSet::new();
        let mut track_pairs = region_match.track_correspondences.clone();
        track_pairs.sort_by(|left, right| {
            left.source_track_id
                .cmp(&right.source_track_id)
                .then_with(|| left.target_track_id.cmp(&right.target_track_id))
        });
        for pair in &track_pairs {
            if !source_track_ids.contains(&pair.source_track_id)
                || !target_track_ids.contains(&pair.target_track_id)
                || !matched_source_ids.insert(pair.source_track_id.clone())
                || !matched_target_ids.insert(pair.target_track_id.clone())
            {
                return Err(EvaluationError::Invalid(
                    "region match contains invalid or duplicate track references".into(),
                ));
            }
            let output_track_id = allocate_track_id(
                &forbidden_track_ids,
                &mut used_track_ids,
                &mut next_track_index,
            )?;
            source_track_map.insert(pair.source_track_id.clone(), output_track_id.clone());
            target_track_map.insert(pair.target_track_id.clone(), output_track_id);
        }
        for track_id in &source_analysis.track_ids {
            if !source_track_map.contains_key(track_id) {
                let output_track_id = allocate_track_id(
                    &forbidden_track_ids,
                    &mut used_track_ids,
                    &mut next_track_index,
                )?;
                source_track_map.insert(track_id.clone(), output_track_id);
            }
        }
        for track_id in &target_analysis.track_ids {
            if !target_track_map.contains_key(track_id) {
                let output_track_id = allocate_track_id(
                    &forbidden_track_ids,
                    &mut used_track_ids,
                    &mut next_track_index,
                )?;
                target_track_map.insert(track_id.clone(), output_track_id);
            }
        }

        let mut used_observation_ids = BTreeSet::new();
        let mut next_observation_index = 0_u64;
        let frames = if morph_amount == 0.0 {
            let store = self.analysis_store_mut(&source_analysis_id)?;
            endpoint_frames(
                &source_view,
                store,
                &source_track_map,
                &forbidden_observation_ids,
                &mut used_observation_ids,
                &mut next_observation_index,
            )?
        } else if morph_amount == 1.0 {
            let store = self.analysis_store_mut(&target_analysis_id)?;
            endpoint_frames(
                &target_view,
                store,
                &target_track_map,
                &forbidden_observation_ids,
                &mut used_observation_ids,
                &mut next_observation_index,
            )?
        } else {
            intermediate_frames(
                &source_view,
                &target_view,
                &source_analysis_id,
                &target_analysis_id,
                &source_samples,
                &target_samples,
                &track_pairs,
                &source_track_map,
                &target_track_map,
                morph_amount,
                source_analysis.timing.sample_rate_hz,
                &forbidden_observation_ids,
                &mut used_observation_ids,
                &mut next_observation_index,
            )?
        };
        let output_timing = if morph_amount == 1.0 {
            target_analysis.timing.clone()
        } else {
            source_analysis.timing.clone()
        };
        let frame_count = u64::try_from(frames.len())
            .ok()
            .filter(|&value| valid_integer(value))
            .ok_or_else(|| {
                EvaluationError::Invalid("morphed frame count exceeds format limit".into())
            })?;
        let output_track_ids: BTreeSet<_> = match morph_amount {
            0.0 => source_track_map.values().cloned().collect(),
            1.0 => target_track_map.values().cloned().collect(),
            _ => used_track_ids,
        };
        let track_ids = output_track_ids.into_iter().collect();
        let EncodedAnalysis { chunks, assets } = encode_analysis_frames(&analysis_id, &frames)?;
        let mut parameters = source_analysis.parameters.clone();
        parameters.insert(
            "spectral_morph".into(),
            serde_json::json!({
                "source_analysis_id": source_analysis_id,
                "target_analysis_id": target_analysis_id,
                "region_match_id": region_match_id,
                "morph_amount": morph_amount,
                "observation_alignment": "normalized_track_position_linear_resampling",
            }),
        );
        let analysis = Analysis {
            id: analysis_id,
            source_id: source_analysis.source_id,
            backend: Backend {
                id: "spivac.spectral_morph".into(),
                version: "1".into(),
                extensions: BTreeMap::new(),
            },
            parameters,
            amplitude_convention: source_analysis.amplitude_convention,
            timing: output_timing,
            frame_count,
            track_ids,
            chunks,
            extensions: source_analysis.extensions,
        };
        Ok(PersistableAnalysis { analysis, assets })
    }

    fn analysis_metadata(&self, analysis_id: &AnalysisId) -> Result<&Analysis, EvaluationError> {
        self.analyses
            .get(analysis_id)
            .map(AnalysisStore::metadata)
            .ok_or_else(|| {
                EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
            })
    }

    fn analysis_store_mut(
        &mut self,
        analysis_id: &AnalysisId,
    ) -> Result<&mut AnalysisStore, EvaluationError> {
        self.analyses.get_mut(analysis_id).ok_or_else(|| {
            EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
        })
    }

    fn source_analysis_id(&self, target: &NodeId) -> Result<AnalysisId, EvaluationError> {
        let mut current = target;
        loop {
            let node = self
                .graph
                .get(current)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {current}")))?;
            if let Transformation::Source { analysis_id, .. } = &node.operation {
                return Ok(analysis_id.clone());
            }
            current = node
                .inputs
                .first()
                .ok_or_else(|| EvaluationError::Invalid(format!("missing input for {current}")))?;
        }
    }

    fn temporal_frame_count(&self, target: &NodeId) -> Result<u64, EvaluationError> {
        let mut current = target;
        loop {
            let node = self
                .graph
                .get(current)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {current}")))?;
            if node.output_kind != MaterialKind::Temporal {
                return Err(EvaluationError::Invalid(
                    "frame scope requires temporal material".into(),
                ));
            }
            if let Transformation::Source { analysis_id, .. } = &node.operation {
                return self
                    .analyses
                    .get(analysis_id)
                    .map(|store| store.metadata().frame_count)
                    .ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
                    });
            }
            current = node
                .inputs
                .first()
                .ok_or_else(|| EvaluationError::Invalid(format!("missing input for {current}")))?;
        }
    }

    /// Evaluate a half-open range of temporal analysis frame indices.
    pub fn evaluate_frames(
        &mut self,
        target: &NodeId,
        start: u64,
        end: u64,
    ) -> Result<Arc<ComputedView>, EvaluationError> {
        if self.graph.get(target).is_some_and(|node| {
            matches!(
                &node.operation,
                Transformation::CreateCorrespondence { .. }
                    | Transformation::CreateRegionMatch { .. }
                    | Transformation::CreateSpectralMorph { .. }
            )
        }) {
            return Err(EvaluationError::Invalid(
                "this operation does not expose temporal frames directly".into(),
            ));
        }
        let count = self.temporal_frame_count(target)?;
        if start > end || end > count {
            return Err(EvaluationError::Invalid("invalid frame range".into()));
        }
        let scope = Some((start, end));
        let key = self.cache_key(target, scope)?;
        if let Some(result) = self.cache.get(&key)? {
            if self.cache_key(target, scope)? != key {
                return Err(EvaluationError::Invalid(
                    "analysis archive changed during evaluation".into(),
                ));
            }
            return Ok(result);
        }
        let mut path = Vec::new();
        let mut current = target;
        loop {
            let node = self
                .graph
                .get(current)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {current}")))?;
            path.push(node.clone());
            if matches!(node.operation, Transformation::Source { .. }) {
                break;
            }
            current = node
                .inputs
                .first()
                .ok_or_else(|| EvaluationError::Invalid(format!("missing input for {current}")))?;
        }
        path.reverse();
        let mut results = BTreeMap::new();
        let mut offset = 0;
        for (index, node) in path.iter().enumerate().rev() {
            if let Some(result) = self.cache.get(&self.cache_key(&node.id, scope)?)? {
                results.insert(node.id.clone(), result);
                offset = index + 1;
                break;
            }
        }
        for node in path.into_iter().skip(offset) {
            let node_key = self.cache_key(&node.id, scope)?;
            let result = match &node.operation {
                Transformation::Source { analysis_id, .. } => {
                    let store = self.analyses.get_mut(analysis_id).ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
                    })?;
                    let result = (|| {
                        let mut frames = Vec::new();
                        let mut ids = BTreeSet::new();
                        for index in 0..store.metadata().chunks.len() {
                            let descriptor = &store.metadata().chunks[index];
                            if descriptor.first_frame >= end
                                || descriptor.first_frame + descriptor.frame_count <= start
                            {
                                continue;
                            }
                            let chunk = store.chunk(index)?;
                            for frame in chunk.iter().filter(|frame| {
                                frame.frame_index >= start && frame.frame_index < end
                            }) {
                                if frames.last().is_some_and(|previous: &ComputedFrame| {
                                    previous.timestamp_seconds > frame.timestamp_seconds
                                }) || frame
                                    .observations
                                    .iter()
                                    .any(|observation| !ids.insert(observation.id.clone()))
                                {
                                    return Err(EvaluationError::Invalid(
                                        "invalid ordering or duplicate observations in scoped analysis"
                                            .into(),
                                    ));
                                }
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
                        Ok(frames)
                    })();
                    store.clear_cache();
                    ComputedView {
                        kind: MaterialKind::Temporal,
                        frames: result?,
                    }
                }
                _ => {
                    let input_id = node
                        .inputs
                        .first()
                        .ok_or_else(|| EvaluationError::Invalid("missing input".into()))?;
                    let input =
                        Arc::clone(results.get(input_id).ok_or_else(|| {
                            EvaluationError::Invalid("missing scoped input".into())
                        })?);
                    if node.enabled {
                        if let Some(selection_id) = operation_selection(&node.operation) {
                            let selection = self
                                .selections
                                .iter()
                                .find(|selection| &selection.id == selection_id)
                                .ok_or_else(|| {
                                    EvaluationError::Invalid(format!(
                                        "missing selection {selection_id}"
                                    ))
                                })?
                                .clone();
                            self.validate_scoped_members(input_id, &input, &selection)?;
                        }
                        self.apply(input_id, &input, &node.operation, false)?
                    } else {
                        (*input).clone()
                    }
                }
            };
            let result = Arc::new(result);
            if self.cache_key(&node.id, scope)? != node_key || self.cache_key(target, scope)? != key
            {
                return Err(EvaluationError::Invalid(
                    "analysis archive changed during evaluation".into(),
                ));
            }
            self.cache.insert(node_key, Arc::clone(&result))?;
            results.insert(node.id, result);
        }
        results
            .get(target)
            .cloned()
            .ok_or_else(|| EvaluationError::Invalid("missing scoped result".into()))
    }

    fn apply(
        &self,
        input_id: &NodeId,
        input: &ComputedView,
        operation: &Transformation,
        validate_members: bool,
    ) -> Result<ComputedView, EvaluationError> {
        let selection_id = operation_selection(operation);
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
                    if validate_members
                        && !input.frames.iter().any(|frame| {
                            frame
                                .observations
                                .iter()
                                .any(|observation| matches_member(member, observation))
                        })
                    {
                        return Err(EvaluationError::Invalid(format!(
                            "selection {} has an unresolved member",
                            selection.id
                        )));
                    }
                }
            }
        }
        let mut result = input.clone();
        if let Transformation::ExtractRegion {
            time_start_seconds,
            time_end_seconds,
            min_frequency_hz,
            max_frequency_hz,
            ..
        } = operation
        {
            result.frames.retain(|frame| {
                frame.timestamp_seconds >= *time_start_seconds
                    && frame.timestamp_seconds <= *time_end_seconds
            });
            for frame in &mut result.frames {
                frame.observations.retain(|observation| {
                    observation.observation.frequency_hz >= *min_frequency_hz
                        && observation.observation.frequency_hz <= *max_frequency_hz
                });
            }
            return Ok(result);
        }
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
                    Transformation::FrequencyTransform { mode, .. } => {
                        let frequency = observation.frequency_hz;
                        observation.frequency_hz = match mode {
                            FrequencyTransformMode::Additive { delta_hz } => frequency + delta_hz,
                            FrequencyTransformMode::Multiplicative { ratio } => frequency * ratio,
                            FrequencyTransformMode::MultiplicativeAroundPivot {
                                ratio,
                                pivot_hz,
                            } => {
                                if *ratio == 1.0 {
                                    frequency
                                } else {
                                    pivot_hz + (frequency - pivot_hz) * ratio
                                }
                            }
                            FrequencyTransformMode::Exponential { exponent, pivot_hz } => {
                                if *exponent == 1.0 || frequency == *pivot_hz {
                                    frequency
                                } else if *pivot_hz == 0.0 {
                                    frequency.powf(*exponent)
                                } else {
                                    let log_pivot = pivot_hz.ln();
                                    (log_pivot + *exponent * (frequency.ln() - log_pivot)).exp()
                                }
                            }
                            FrequencyTransformMode::Invert { pivot_hz } => {
                                *pivot_hz * (*pivot_hz / frequency)
                            }
                        };
                    }
                    Transformation::HarmonicStretch {
                        fundamental_hz,
                        ratio,
                        ..
                    } => {
                        let frequency = observation.frequency_hz;
                        observation.frequency_hz = if *ratio == 1.0 {
                            frequency
                        } else {
                            *fundamental_hz + (frequency - *fundamental_hz) * *ratio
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
                    Transformation::QuantizeToScale {
                        root_frequency_hz,
                        scale,
                        tolerance_cents,
                        ..
                    } => {
                        observation.frequency_hz = quantize_to_scale(
                            observation.frequency_hz,
                            *root_frequency_hz,
                            *scale,
                            *tolerance_cents,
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

    fn validate_scoped_members(
        &mut self,
        input_id: &NodeId,
        input: &ComputedView,
        selection: &Selection,
    ) -> Result<(), EvaluationError> {
        let SelectionDefinition::Captured { members, .. } = &selection.definition else {
            return Ok(());
        };
        let mut missing: Vec<_> = members
            .iter()
            .filter(|member| {
                !input.frames.iter().any(|frame| {
                    frame
                        .observations
                        .iter()
                        .any(|observation| matches_member(member, observation))
                })
            })
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let mut current = input_id;
        let chunks = loop {
            let node = self
                .graph
                .get(current)
                .ok_or_else(|| EvaluationError::Invalid(format!("missing node {current}")))?;
            if let Transformation::Source { analysis_id, .. } = &node.operation {
                let store = self.analyses.get(analysis_id).ok_or_else(|| {
                    EvaluationError::Invalid(format!("missing analysis store {analysis_id}"))
                })?;
                break store
                    .metadata()
                    .chunks
                    .iter()
                    .map(|chunk| (chunk.first_frame, chunk.first_frame + chunk.frame_count))
                    .collect::<Vec<_>>();
            }
            current = node
                .inputs
                .first()
                .ok_or_else(|| EvaluationError::Invalid(format!("missing input for {current}")))?;
        };
        for (start, end) in chunks {
            let view = self.evaluate_frames(input_id, start, end)?;
            missing.retain(|member| {
                !view.frames.iter().any(|frame| {
                    frame
                        .observations
                        .iter()
                        .any(|observation| matches_member(member, observation))
                })
            });
            if missing.is_empty() {
                return Ok(());
            }
        }
        Err(EvaluationError::Invalid(format!(
            "selection {} has an unresolved member",
            selection.id
        )))
    }
}

#[derive(Clone)]
struct MorphSample {
    timestamp_seconds: f64,
    observation: Observation,
}

struct MorphEvent {
    timestamp_seconds: f64,
    observation: Option<Observation>,
    order: u64,
}

fn track_samples(
    view: &ComputedView,
    analysis_id: &AnalysisId,
) -> Result<BTreeMap<TrackId, Vec<MorphSample>>, EvaluationError> {
    let mut tracks: BTreeMap<TrackId, Vec<MorphSample>> = BTreeMap::new();
    for frame in &view.frames {
        if !frame.timestamp_seconds.is_finite() || frame.timestamp_seconds < 0.0 {
            return Err(EvaluationError::Invalid(
                "analysis contains an invalid frame timestamp".into(),
            ));
        }
        for computed in &frame.observations {
            if &computed.analysis_id != analysis_id {
                return Err(EvaluationError::Invalid(
                    "spectral morph input contains observations from multiple analyses".into(),
                ));
            }
            if let Some(track_id) = &computed.observation.track_id {
                tracks
                    .entry(track_id.clone())
                    .or_default()
                    .push(MorphSample {
                        timestamp_seconds: frame.timestamp_seconds,
                        observation: computed.observation.clone(),
                    });
            }
        }
    }
    Ok(tracks)
}

fn observation_ids(view: &ComputedView) -> BTreeSet<ObservationId> {
    view.frames
        .iter()
        .flat_map(|frame| frame.observations.iter())
        .map(|computed| computed.observation.id.clone())
        .collect()
}

fn allocate_track_id(
    forbidden: &BTreeSet<TrackId>,
    used: &mut BTreeSet<TrackId>,
    next_index: &mut u64,
) -> Result<TrackId, EvaluationError> {
    loop {
        let candidate = TrackId::new(format!("morph_track_{}", *next_index))
            .map_err(|error| EvaluationError::Invalid(error.to_string()))?;
        *next_index = next_index.checked_add(1).ok_or_else(|| {
            EvaluationError::Invalid("morphed track identifier count overflow".into())
        })?;
        if !forbidden.contains(&candidate) && used.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
}

fn allocate_observation_id(
    forbidden: &BTreeSet<ObservationId>,
    used: &mut BTreeSet<ObservationId>,
    next_index: &mut u64,
) -> Result<ObservationId, EvaluationError> {
    loop {
        let candidate = ObservationId::new(format!("morph_observation_{}", *next_index))
            .map_err(|error| EvaluationError::Invalid(error.to_string()))?;
        *next_index = next_index.checked_add(1).ok_or_else(|| {
            EvaluationError::Invalid("morphed observation identifier count overflow".into())
        })?;
        if !forbidden.contains(&candidate) && used.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
}

fn endpoint_frames(
    view: &ComputedView,
    store: &mut AnalysisStore,
    track_map: &BTreeMap<TrackId, TrackId>,
    forbidden_observation_ids: &BTreeSet<ObservationId>,
    used_observation_ids: &mut BTreeSet<ObservationId>,
    next_observation_index: &mut u64,
) -> Result<Vec<AnalysisFrame>, EvaluationError> {
    let mut frames = Vec::with_capacity(view.frames.len());
    for (index, computed_frame) in view.frames.iter().enumerate() {
        let source_frame = store.frame(computed_frame.frame_index)?;
        let frame_index = u64::try_from(index)
            .ok()
            .filter(|&value| valid_integer(value))
            .ok_or_else(|| {
                EvaluationError::Invalid("morphed frame count exceeds format limit".into())
            })?;
        let mut observations = Vec::with_capacity(computed_frame.observations.len());
        for computed in &computed_frame.observations {
            let mut observation = computed.observation.clone();
            observation.id = allocate_observation_id(
                forbidden_observation_ids,
                used_observation_ids,
                next_observation_index,
            )?;
            observation.track_id = observation
                .track_id
                .as_ref()
                .map(|track_id| {
                    track_map.get(track_id).cloned().ok_or_else(|| {
                        EvaluationError::Invalid(format!("missing morphed track ID for {track_id}"))
                    })
                })
                .transpose()?;
            observations.push(observation);
        }
        frames.push(AnalysisFrame {
            frame_index,
            sample_index: source_frame.sample_index,
            timestamp_seconds: source_frame.timestamp_seconds,
            observations,
            extensions: source_frame.extensions,
        });
    }
    store.clear_cache();
    Ok(frames)
}

#[allow(clippy::too_many_arguments)]
fn intermediate_frames(
    source_view: &ComputedView,
    target_view: &ComputedView,
    source_analysis_id: &AnalysisId,
    target_analysis_id: &AnalysisId,
    source_samples: &BTreeMap<TrackId, Vec<MorphSample>>,
    target_samples: &BTreeMap<TrackId, Vec<MorphSample>>,
    track_pairs: &[TrackCorrespondenceRef],
    source_track_map: &BTreeMap<TrackId, TrackId>,
    target_track_map: &BTreeMap<TrackId, TrackId>,
    morph_amount: f64,
    sample_rate_hz: u64,
    forbidden_observation_ids: &BTreeSet<ObservationId>,
    used_observation_ids: &mut BTreeSet<ObservationId>,
    next_observation_index: &mut u64,
) -> Result<Vec<AnalysisFrame>, EvaluationError> {
    let mut events = Vec::new();
    let mut next_order = 0_u64;
    for (view, analysis_id) in [
        (source_view, source_analysis_id),
        (target_view, target_analysis_id),
    ] {
        for frame in &view.frames {
            push_morph_event(&mut events, &mut next_order, frame.timestamp_seconds, None)?;
            if frame
                .observations
                .iter()
                .any(|observation| &observation.analysis_id != analysis_id)
            {
                return Err(EvaluationError::Invalid(
                    "spectral morph input contains observations from multiple analyses".into(),
                ));
            }
        }
    }

    let mut matched_source_ids = BTreeSet::new();
    let mut matched_target_ids = BTreeSet::new();
    for pair in track_pairs {
        matched_source_ids.insert(pair.source_track_id.clone());
        matched_target_ids.insert(pair.target_track_id.clone());
        let source = source_samples
            .get(&pair.source_track_id)
            .filter(|samples| !samples.is_empty())
            .ok_or_else(|| {
                EvaluationError::Invalid(format!(
                    "matched source track {} has no observations",
                    pair.source_track_id
                ))
            })?;
        let target = target_samples
            .get(&pair.target_track_id)
            .filter(|samples| !samples.is_empty())
            .ok_or_else(|| {
                EvaluationError::Invalid(format!(
                    "matched target track {} has no observations",
                    pair.target_track_id
                ))
            })?;
        let output_track_id = source_track_map
            .get(&pair.source_track_id)
            .filter(|output| target_track_map.get(&pair.target_track_id) == Some(*output))
            .ok_or_else(|| {
                EvaluationError::Invalid("matched track mapping is inconsistent".into())
            })?;
        let sample_count = source.len().max(target.len());
        for index in 0..sample_count {
            let position = if sample_count == 1 {
                0.0
            } else {
                index as f64 / (sample_count - 1) as f64
            };
            let source_sample = sample_track_at(source, position)?;
            let target_sample = sample_track_at(target, position)?;
            let timestamp_seconds = interpolate(
                source_sample.timestamp_seconds,
                target_sample.timestamp_seconds,
                morph_amount,
            )?;
            let mut observation = source_sample.observation.clone();
            observation.frequency_hz = interpolate(
                source_sample.observation.frequency_hz,
                target_sample.observation.frequency_hz,
                morph_amount,
            )?;
            observation.amplitude = interpolate(
                source_sample.observation.amplitude,
                target_sample.observation.amplitude,
                morph_amount,
            )?;
            if observation.frequency_hz <= 0.0 || observation.amplitude < 0.0 {
                return Err(EvaluationError::Invalid(
                    "spectral morph produced an invalid frequency or amplitude".into(),
                ));
            }
            observation.phase_radians = None;
            observation.track_id = Some(output_track_id.clone());
            observation.extensions.clear();
            observation.id = allocate_observation_id(
                forbidden_observation_ids,
                used_observation_ids,
                next_observation_index,
            )?;
            push_morph_event(
                &mut events,
                &mut next_order,
                timestamp_seconds,
                Some(observation),
            )?;
        }
    }

    for (track_id, samples) in source_samples {
        if matched_source_ids.contains(track_id) {
            continue;
        }
        let output_track_id = source_track_map.get(track_id).ok_or_else(|| {
            EvaluationError::Invalid(format!("missing morphed track ID for {track_id}"))
        })?;
        for sample in samples {
            let mut observation = faded_observation(&sample.observation, 1.0 - morph_amount)?;
            observation.track_id = Some(output_track_id.clone());
            observation.id = allocate_observation_id(
                forbidden_observation_ids,
                used_observation_ids,
                next_observation_index,
            )?;
            push_morph_event(
                &mut events,
                &mut next_order,
                sample.timestamp_seconds,
                Some(observation),
            )?;
        }
    }
    for (track_id, samples) in target_samples {
        if matched_target_ids.contains(track_id) {
            continue;
        }
        let output_track_id = target_track_map.get(track_id).ok_or_else(|| {
            EvaluationError::Invalid(format!("missing morphed track ID for {track_id}"))
        })?;
        for sample in samples {
            let mut observation = faded_observation(&sample.observation, morph_amount)?;
            observation.track_id = Some(output_track_id.clone());
            observation.id = allocate_observation_id(
                forbidden_observation_ids,
                used_observation_ids,
                next_observation_index,
            )?;
            push_morph_event(
                &mut events,
                &mut next_order,
                sample.timestamp_seconds,
                Some(observation),
            )?;
        }
    }
    for view in [source_view, target_view] {
        for frame in &view.frames {
            for computed in &frame.observations {
                if computed.observation.track_id.is_none() {
                    let weight = if &computed.analysis_id == source_analysis_id {
                        1.0 - morph_amount
                    } else if &computed.analysis_id == target_analysis_id {
                        morph_amount
                    } else {
                        return Err(EvaluationError::Invalid(
                            "spectral morph input contains observations from multiple analyses"
                                .into(),
                        ));
                    };
                    let mut observation = faded_observation(&computed.observation, weight)?;
                    observation.id = allocate_observation_id(
                        forbidden_observation_ids,
                        used_observation_ids,
                        next_observation_index,
                    )?;
                    push_morph_event(
                        &mut events,
                        &mut next_order,
                        frame.timestamp_seconds,
                        Some(observation),
                    )?;
                }
            }
        }
    }

    events.sort_by(|left, right| {
        left.timestamp_seconds
            .total_cmp(&right.timestamp_seconds)
            .then_with(|| left.order.cmp(&right.order))
    });
    let mut frames: Vec<AnalysisFrame> = Vec::new();
    for event in events {
        if frames
            .last()
            .is_none_or(|frame| frame.timestamp_seconds != event.timestamp_seconds)
        {
            let frame_index = u64::try_from(frames.len())
                .ok()
                .filter(|&value| valid_integer(value))
                .ok_or_else(|| {
                    EvaluationError::Invalid("morphed frame count exceeds format limit".into())
                })?;
            frames.push(AnalysisFrame {
                frame_index,
                sample_index: sample_index(event.timestamp_seconds, sample_rate_hz)?,
                timestamp_seconds: event.timestamp_seconds,
                observations: Vec::new(),
                extensions: BTreeMap::new(),
            });
        }
        if let Some(observation) = event.observation {
            frames
                .last_mut()
                .expect("frame created for morph event")
                .observations
                .push(observation);
        }
    }
    Ok(frames)
}

fn sample_track_at(samples: &[MorphSample], position: f64) -> Result<MorphSample, EvaluationError> {
    if samples.is_empty() || !position.is_finite() || !(0.0..=1.0).contains(&position) {
        return Err(EvaluationError::Invalid(
            "cannot resample an empty or invalid track".into(),
        ));
    }
    let scaled_index = position * (samples.len() - 1) as f64;
    let lower_index = scaled_index.floor() as usize;
    let upper_index = scaled_index.ceil() as usize;
    let fraction = scaled_index - lower_index as f64;
    let lower = &samples[lower_index];
    let upper = &samples[upper_index];
    let mut observation = lower.observation.clone();
    observation.frequency_hz = interpolate(
        lower.observation.frequency_hz,
        upper.observation.frequency_hz,
        fraction,
    )?;
    observation.amplitude = interpolate(
        lower.observation.amplitude,
        upper.observation.amplitude,
        fraction,
    )?;
    observation.phase_radians = None;
    observation.extensions.clear();
    Ok(MorphSample {
        timestamp_seconds: interpolate(lower.timestamp_seconds, upper.timestamp_seconds, fraction)?,
        observation,
    })
}

fn interpolate(left: f64, right: f64, amount: f64) -> Result<f64, EvaluationError> {
    let result = left * (1.0 - amount) + right * amount;
    if !result.is_finite() {
        return Err(EvaluationError::Invalid(
            "spectral morph interpolation exceeded the finite numeric range".into(),
        ));
    }
    Ok(result)
}

fn faded_observation(source: &Observation, weight: f64) -> Result<Observation, EvaluationError> {
    let mut observation = source.clone();
    observation.amplitude *= weight;
    if !observation.amplitude.is_finite() || observation.amplitude < 0.0 {
        return Err(EvaluationError::Invalid(
            "spectral morph fade produced an invalid amplitude".into(),
        ));
    }
    Ok(observation)
}

fn push_morph_event(
    events: &mut Vec<MorphEvent>,
    next_order: &mut u64,
    timestamp_seconds: f64,
    observation: Option<Observation>,
) -> Result<(), EvaluationError> {
    if !timestamp_seconds.is_finite() || timestamp_seconds < 0.0 {
        return Err(EvaluationError::Invalid(
            "spectral morph produced an invalid timestamp".into(),
        ));
    }
    let order = *next_order;
    *next_order = next_order
        .checked_add(1)
        .ok_or_else(|| EvaluationError::Invalid("morph event count overflow".into()))?;
    events.push(MorphEvent {
        timestamp_seconds,
        observation,
        order,
    });
    Ok(())
}

fn sample_index(timestamp_seconds: f64, sample_rate_hz: u64) -> Result<u64, EvaluationError> {
    let index = (timestamp_seconds * sample_rate_hz as f64).round();
    if !index.is_finite() || index < 0.0 || index > 9_007_199_254_740_991.0 {
        return Err(EvaluationError::Invalid(
            "morphed sample index exceeds the session format limit".into(),
        ));
    }
    Ok(index as u64)
}

fn operation_selection(operation: &Transformation) -> Option<&SelectionId> {
    match operation {
        Transformation::Transpose { selection_id, .. }
        | Transformation::FrequencyTransform { selection_id, .. }
        | Transformation::HarmonicStretch { selection_id, .. }
        | Transformation::Gain { selection_id, .. }
        | Transformation::Quantize { selection_id, .. }
        | Transformation::QuantizeToScale { selection_id, .. } => selection_id.as_ref(),
        Transformation::Filter { selection_id, .. }
        | Transformation::SetFrequency { selection_id, .. }
        | Transformation::SetAmplitude { selection_id, .. } => Some(selection_id),
        Transformation::Source { .. }
        | Transformation::Freeze { .. }
        | Transformation::ExtractRegion { .. }
        | Transformation::CreateCorrespondence { .. }
        | Transformation::CreateRegionMatch { .. }
        | Transformation::CreateSpectralMorph { .. } => None,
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
                        SelectionRule::AmplitudeThreshold { min_amplitude, .. } => {
                            observation.observation.amplitude >= *min_amplitude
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

fn quantize_to_scale(
    frequency: f64,
    root_frequency_hz: f64,
    scale: QuantizationScale,
    tolerance_cents: f64,
) -> Result<f64, EvaluationError> {
    let relative_cents = (frequency.log2() - root_frequency_hz.log2()) * 1200.0;
    let intervals = match scale {
        QuantizationScale::Chromatic12Tet => &[
            0.0, 100.0, 200.0, 300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0, 1100.0,
        ][..],
        QuantizationScale::Chromatic24Tet => &[
            0.0, 50.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0,
            650.0, 700.0, 750.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1050.0, 1100.0, 1150.0,
        ],
        QuantizationScale::Major => &[0.0, 200.0, 400.0, 500.0, 700.0, 900.0, 1100.0],
        QuantizationScale::NaturalMinor => &[0.0, 200.0, 300.0, 500.0, 700.0, 800.0, 1000.0],
        QuantizationScale::PentatonicMajor => &[0.0, 200.0, 400.0, 700.0, 900.0],
        QuantizationScale::PentatonicMinor => &[0.0, 300.0, 500.0, 700.0, 1000.0],
    };
    let mut best: Option<(f64, f64)> = None;
    for interval in intervals {
        let lower_octave = ((relative_cents - interval) / 1200.0).floor();
        for octave in [lower_octave, lower_octave + 1.0] {
            let candidate_cents = interval + octave * 1200.0;
            let distance = (relative_cents - candidate_cents).abs();
            if best.is_none_or(|(best_distance, best_cents)| {
                distance < best_distance
                    || (distance == best_distance && candidate_cents < best_cents)
            }) {
                best = Some((distance, candidate_cents));
            }
        }
    }

    let (distance, candidate_cents) =
        best.ok_or_else(|| EvaluationError::Invalid("empty quantization scale".into()))?;
    if distance > tolerance_cents {
        return Ok(frequency);
    }

    let quantized = 2.0_f64.powf(root_frequency_hz.log2() + candidate_cents / 1200.0);
    if quantized.is_finite() && quantized > 0.0 {
        Ok(quantized)
    } else {
        Err(EvaluationError::Invalid(
            "scale quantization produced an invalid frequency".into(),
        ))
    }
}

#[derive(Debug, Clone, Copy)]
struct TrackStatistics {
    count: usize,
    mean_frequency_hz: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
    start_seconds: f64,
    end_seconds: f64,
}

impl TrackStatistics {
    fn new(frequency_hz: f64, timestamp_seconds: f64) -> Self {
        Self {
            count: 1,
            mean_frequency_hz: frequency_hz,
            min_frequency_hz: frequency_hz,
            max_frequency_hz: frequency_hz,
            start_seconds: timestamp_seconds,
            end_seconds: timestamp_seconds,
        }
    }

    fn add(&mut self, frequency_hz: f64, timestamp_seconds: f64) {
        self.count += 1;
        self.mean_frequency_hz += (frequency_hz - self.mean_frequency_hz) / self.count as f64;
        self.min_frequency_hz = self.min_frequency_hz.min(frequency_hz);
        self.max_frequency_hz = self.max_frequency_hz.max(frequency_hz);
        self.start_seconds = self.start_seconds.min(timestamp_seconds);
        self.end_seconds = self.end_seconds.max(timestamp_seconds);
    }

    fn frequency_range_hz(self) -> f64 {
        self.max_frequency_hz - self.min_frequency_hz
    }

    fn duration_seconds(self) -> f64 {
        self.end_seconds - self.start_seconds
    }
}

fn track_statistics(
    view: &ComputedView,
    analysis_id: &AnalysisId,
) -> Result<BTreeMap<TrackId, TrackStatistics>, EvaluationError> {
    let mut tracks = BTreeMap::new();
    for frame in &view.frames {
        for computed in &frame.observations {
            if &computed.analysis_id != analysis_id {
                return Err(EvaluationError::Invalid(
                    "correspondence input contains observations from multiple analyses".into(),
                ));
            }
            if !computed.observation.frequency_hz.is_finite()
                || computed.observation.frequency_hz <= 0.0
                || !frame.timestamp_seconds.is_finite()
                || frame.timestamp_seconds < 0.0
            {
                return Err(EvaluationError::Invalid(
                    "correspondence input contains invalid observation data".into(),
                ));
            }
            if let Some(track_id) = &computed.observation.track_id {
                tracks
                    .entry(track_id.clone())
                    .and_modify(|statistics: &mut TrackStatistics| {
                        statistics.add(computed.observation.frequency_hz, frame.timestamp_seconds)
                    })
                    .or_insert_with(|| {
                        TrackStatistics::new(
                            computed.observation.frequency_hz,
                            frame.timestamp_seconds,
                        )
                    });
            }
        }
    }
    if tracks.values().any(|statistics| {
        !statistics.mean_frequency_hz.is_finite()
            || !statistics.frequency_range_hz().is_finite()
            || !statistics.duration_seconds().is_finite()
    }) {
        return Err(EvaluationError::Invalid(
            "track statistics exceed the finite numeric range".into(),
        ));
    }
    Ok(tracks)
}

fn correspondence_cost(
    source: TrackStatistics,
    target: TrackStatistics,
    max_mean_frequency_difference_hz: f64,
    max_duration_ratio: f64,
) -> Option<f64> {
    let mean_frequency_difference = (source.mean_frequency_hz - target.mean_frequency_hz).abs();
    if mean_frequency_difference > max_mean_frequency_difference_hz {
        return None;
    }

    let source_duration = source.duration_seconds();
    let target_duration = target.duration_seconds();
    let duration_ratio = match (source_duration, target_duration) {
        (0.0, 0.0) => 1.0,
        (0.0, _) | (_, 0.0) => f64::INFINITY,
        _ => (source_duration / target_duration).max(target_duration / source_duration),
    };
    if !duration_ratio.is_finite() || duration_ratio > max_duration_ratio {
        return None;
    }

    let mean_frequency_cost = if max_mean_frequency_difference_hz == 0.0 {
        0.0
    } else {
        mean_frequency_difference / max_mean_frequency_difference_hz
    };
    let source_range = source.frequency_range_hz();
    let target_range = target.frequency_range_hz();
    let range_scale = source_range.max(target_range);
    let range_cost = if range_scale == 0.0 {
        0.0
    } else {
        (source_range - target_range).abs() / range_scale
    };
    let duration_cost = if max_duration_ratio == 1.0 {
        0.0
    } else {
        (duration_ratio - 1.0) / (max_duration_ratio - 1.0)
    };
    let cost = mean_frequency_cost + range_cost + duration_cost;
    cost.is_finite().then_some(cost)
}

fn assign_correspondence_tracks(
    source: &BTreeMap<TrackId, TrackStatistics>,
    target: &BTreeMap<TrackId, TrackStatistics>,
    max_mean_frequency_difference_hz: f64,
    max_duration_ratio: f64,
) -> Result<Vec<(TrackId, TrackId, f64)>, EvaluationError> {
    let source_tracks: Vec<_> = source.iter().collect();
    let target_tracks: Vec<_> = target.iter().collect();
    let source_count = source_tracks.len();
    let target_count = target_tracks.len();
    let size = source_count
        .checked_add(target_count)
        .ok_or_else(|| EvaluationError::Invalid("correspondence matrix size overflow".into()))?;
    if size == 0 {
        return Ok(Vec::new());
    }
    size.checked_mul(size)
        .ok_or_else(|| EvaluationError::Invalid("correspondence matrix size overflow".into()))?;

    const UNMATCHED_COST: f64 = 4.0;
    let forbidden_cost = UNMATCHED_COST * (size as f64 + 1.0);
    let mut costs = vec![vec![0.0; size]; size];
    for (source_index, (_, source_statistics)) in source_tracks.iter().enumerate() {
        for (target_index, (_, target_statistics)) in target_tracks.iter().enumerate() {
            costs[source_index][target_index] = correspondence_cost(
                **source_statistics,
                **target_statistics,
                max_mean_frequency_difference_hz,
                max_duration_ratio,
            )
            .unwrap_or(forbidden_cost);
        }
        for dummy_index in 0..source_count {
            costs[source_index][target_count + dummy_index] = if source_index == dummy_index {
                UNMATCHED_COST
            } else {
                forbidden_cost
            };
        }
    }
    for target_index in 0..target_count {
        let row = source_count + target_index;
        for (candidate, cost) in costs[row][..target_count].iter_mut().enumerate() {
            *cost = if target_index == candidate {
                UNMATCHED_COST
            } else {
                forbidden_cost
            };
        }
    }

    let assignments = crate::analysis_engine::hungarian_assignment(&costs);
    let mut result = Vec::new();
    for (source_index, &target_index) in assignments.iter().take(source_count).enumerate() {
        if target_index >= target_count {
            continue;
        }
        let (source_track_id, source_statistics) = source_tracks[source_index];
        let (target_track_id, target_statistics) = target_tracks[target_index];
        if let Some(cost) = correspondence_cost(
            *source_statistics,
            *target_statistics,
            max_mean_frequency_difference_hz,
            max_duration_ratio,
        ) {
            result.push((source_track_id.clone(), target_track_id.clone(), cost));
        }
    }
    Ok(result)
}

struct EncodedAnalysis {
    chunks: Vec<ChunkDescriptor>,
    assets: BTreeMap<String, Vec<u8>>,
}

fn encode_analysis_frames(
    analysis_id: &AnalysisId,
    frames: &[AnalysisFrame],
) -> Result<EncodedAnalysis, EvaluationError> {
    encode_analysis_frames_with_limit(
        analysis_id,
        frames,
        crate::session::MAX_ANALYSIS_CHUNK_BYTES,
    )
}

fn encode_analysis_frames_with_limit(
    analysis_id: &AnalysisId,
    frames: &[AnalysisFrame],
    max_chunk_bytes: u64,
) -> Result<EncodedAnalysis, EvaluationError> {
    if frames.is_empty() {
        return Ok(EncodedAnalysis {
            chunks: Vec::new(),
            assets: BTreeMap::new(),
        });
    }

    let mut chunks = Vec::new();
    let mut assets = BTreeMap::new();
    let mut first_frame = 0_u64;
    let mut frame_count = 0_u64;
    let mut bytes = Vec::new();
    for frame in frames {
        let encoded = serde_json::to_vec(frame).map_err(|error| {
            EvaluationError::Invalid(format!("cannot encode extracted frame: {error}"))
        })?;
        let next_size = u64::try_from(encoded.len())
            .ok()
            .and_then(|length| (bytes.len() as u64).checked_add(length))
            .and_then(|length| length.checked_add(1))
            .ok_or_else(|| EvaluationError::Invalid("extracted chunk size overflow".into()))?;
        if next_size > max_chunk_bytes {
            if frame_count == 0 {
                return Err(EvaluationError::Invalid(
                    "an extracted frame exceeds the session chunk size limit".into(),
                ));
            }
            push_analysis_chunk(
                analysis_id,
                first_frame,
                frame_count,
                std::mem::take(&mut bytes),
                &mut chunks,
                &mut assets,
            )?;
            first_frame = first_frame.checked_add(frame_count).ok_or_else(|| {
                EvaluationError::Invalid("extracted frame count exceeds format limit".into())
            })?;
            frame_count = 0;
            let frame_size = u64::try_from(encoded.len())
                .ok()
                .and_then(|length| length.checked_add(1))
                .ok_or_else(|| EvaluationError::Invalid("extracted chunk size overflow".into()))?;
            if frame_size > max_chunk_bytes {
                return Err(EvaluationError::Invalid(
                    "an extracted frame exceeds the session chunk size limit".into(),
                ));
            }
        }
        bytes.extend(encoded);
        bytes.push(b'\n');
        frame_count = frame_count.checked_add(1).ok_or_else(|| {
            EvaluationError::Invalid("extracted frame count exceeds format limit".into())
        })?;
    }

    if frame_count > 0 {
        push_analysis_chunk(
            analysis_id,
            first_frame,
            frame_count,
            bytes,
            &mut chunks,
            &mut assets,
        )?;
    }
    Ok(EncodedAnalysis { chunks, assets })
}

fn push_analysis_chunk(
    analysis_id: &AnalysisId,
    first_frame: u64,
    frame_count: u64,
    bytes: Vec<u8>,
    chunks: &mut Vec<ChunkDescriptor>,
    assets: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), EvaluationError> {
    if !valid_integer(first_frame) || !valid_integer(frame_count) {
        return Err(EvaluationError::Invalid(
            "extracted frame count exceeds format limit".into(),
        ));
    }
    let chunk_index = chunks.len();
    let path = format!("analyses/{analysis_id}/chunk-{chunk_index}.jsonl");
    let descriptor = ChunkDescriptor {
        path: path.clone(),
        first_frame,
        frame_count,
        byte_length: bytes.len() as u64,
        sha256: format!("{:x}", Sha256::digest(&bytes)),
        extensions: BTreeMap::new(),
    };
    chunks.push(descriptor);
    assets.insert(path, bytes);
    Ok(())
}

#[cfg(test)]
mod tests;
