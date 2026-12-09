use crate::domain::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GraphError {
    #[error("duplicate graph node {0}")]
    DuplicateNode(NodeId),
    #[error("node {node} references missing input {input}")]
    MissingInput { node: NodeId, input: NodeId },
    #[error("node {node} references missing analysis {analysis}")]
    MissingAnalysis { node: NodeId, analysis: AnalysisId },
    #[error("node {node} references missing selection {selection}")]
    MissingSelection {
        node: NodeId,
        selection: SelectionId,
    },
    #[error("invalid node {node}: {reason}")]
    InvalidNode { node: NodeId, reason: String },
    #[error("transformation graph contains a cycle")]
    Cycle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TransformationGraph {
    nodes: BTreeMap<NodeId, TransformationNode>,
}

impl TransformationGraph {
    pub fn new(nodes: &[TransformationNode]) -> Result<Self, GraphError> {
        let mut by_id = BTreeMap::new();
        for node in nodes {
            if by_id.insert(node.id.clone(), node.clone()).is_some() {
                return Err(GraphError::DuplicateNode(node.id.clone()));
            }
        }
        let graph = Self { nodes: by_id };
        graph.topological_order()?;
        Ok(graph)
    }

    pub fn get(&self, id: &NodeId) -> Option<&TransformationNode> {
        self.nodes.get(id)
    }

    pub fn topological_order(&self) -> Result<Vec<NodeId>, GraphError> {
        let mut indegree = BTreeMap::new();
        let mut children: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
        for node in self.nodes.values() {
            indegree.insert(node.id.clone(), node.inputs.len());
            for input in &node.inputs {
                if !self.nodes.contains_key(input) {
                    return Err(GraphError::MissingInput {
                        node: node.id.clone(),
                        input: input.clone(),
                    });
                }
                children
                    .entry(input.clone())
                    .or_default()
                    .push(node.id.clone());
            }
        }
        let mut ready: VecDeque<_> = indegree
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(id, _)| id.clone())
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = ready.pop_front() {
            order.push(id.clone());
            if let Some(dependents) = children.get(&id) {
                for child in dependents {
                    if let Some(count) = indegree.get_mut(child) {
                        *count -= 1;
                        if *count == 0 {
                            ready.push_back(child.clone());
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err(GraphError::Cycle);
        }
        Ok(order)
    }

    pub fn validate(
        &self,
        analyses: &[Analysis],
        selections: &[Selection],
    ) -> Result<(), GraphError> {
        let analysis_ids: BTreeSet<_> = analyses.iter().map(|a| &a.id).collect();
        let mut graph_result_ids = BTreeSet::new();
        for id in self.topological_order()? {
            let node = &self.nodes[&id];
            let invalid = |reason: &str| GraphError::InvalidNode {
                node: id.clone(),
                reason: reason.into(),
            };
            if node.kind_version != 1 {
                return Err(invalid("unsupported node version"));
            }
            if node.inputs.len() > 1
                && !matches!(
                    node.operation,
                    Transformation::CreateCorrespondence { .. }
                        | Transformation::CreateRegionMatch { .. }
                        | Transformation::CreateSpectralMorph { .. }
                )
            {
                return Err(invalid("expected at most one input"));
            }
            let input_kinds: Vec<_> = node
                .inputs
                .iter()
                .map(|input| self.nodes[input].output_kind)
                .collect();
            let input_kind = if input_kinds.len() == 1 {
                input_kinds.first().copied()
            } else {
                None
            };
            let selection = match &node.operation {
                Transformation::Source { analysis_id, .. } => {
                    if input_kind.is_some()
                        || !node.enabled
                        || node.output_kind != MaterialKind::Temporal
                    {
                        return Err(invalid(
                            "source must be enabled, temporal, and have no input",
                        ));
                    }
                    if !analysis_ids.contains(analysis_id) {
                        return Err(GraphError::MissingAnalysis {
                            node: id.clone(),
                            analysis: analysis_id.clone(),
                        });
                    }
                    None
                }
                Transformation::Freeze {
                    requested_seconds,
                    resolved_frame_index,
                    resolved_seconds,
                    ..
                } => {
                    if input_kind != Some(MaterialKind::Temporal)
                        || node.output_kind != MaterialKind::Static
                        || !node.enabled
                        || !nonnegative(*requested_seconds)
                        || !nonnegative(*resolved_seconds)
                        || !valid_integer(*resolved_frame_index)
                    {
                        return Err(invalid("invalid freeze input, output, or time"));
                    }
                    None
                }
                Transformation::CreateCorrespondence {
                    correspondence_set_id,
                    max_mean_frequency_difference_hz,
                    max_duration_ratio,
                    ..
                } => {
                    let source_analysis_id =
                        node.inputs
                            .first()
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    let target_analysis_id =
                        node.inputs
                            .get(1)
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    if !node.enabled
                        || node.output_kind != MaterialKind::Correspondence
                        || input_kinds != [MaterialKind::Temporal, MaterialKind::Temporal]
                        || source_analysis_id.is_none()
                        || target_analysis_id.is_none()
                        || source_analysis_id == target_analysis_id
                        || !nonnegative(*max_mean_frequency_difference_hz)
                        || !max_duration_ratio.is_finite()
                        || *max_duration_ratio < 1.0
                        || !graph_result_ids.insert(correspondence_set_id.as_str())
                    {
                        return Err(invalid("invalid track correspondence inputs or parameters"));
                    }
                    None
                }
                Transformation::CreateRegionMatch {
                    region_match_id,
                    correspondence_set_id,
                    ..
                } => {
                    let source_analysis_id =
                        node.inputs
                            .first()
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    let target_analysis_id =
                        node.inputs
                            .get(1)
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    let correspondence_node =
                        node.inputs.get(2).and_then(|input| self.nodes.get(input));
                    let correspondence_matches = correspondence_node.is_some_and(|candidate| {
                        matches!(
                            &candidate.operation,
                            Transformation::CreateCorrespondence {
                                correspondence_set_id: candidate_id,
                                ..
                            } if candidate_id == correspondence_set_id
                        )
                    });
                    let correspondence_analyses_match =
                        correspondence_node.is_some_and(|candidate| {
                            candidate.inputs.len() == 2
                                && source_analysis_id.is_some()
                                && target_analysis_id.is_some()
                                && candidate.inputs.first().and_then(|input| {
                                    match &self.nodes[input].operation {
                                        Transformation::Source { analysis_id, .. } => {
                                            Some(analysis_id)
                                        }
                                        _ => None,
                                    }
                                }) == source_analysis_id
                                && candidate.inputs.get(1).and_then(|input| {
                                    match &self.nodes[input].operation {
                                        Transformation::Source { analysis_id, .. } => {
                                            Some(analysis_id)
                                        }
                                        _ => None,
                                    }
                                }) == target_analysis_id
                        });
                    if !node.enabled
                        || node.output_kind != MaterialKind::RegionMatch
                        || input_kinds
                            != [
                                MaterialKind::Temporal,
                                MaterialKind::Temporal,
                                MaterialKind::Correspondence,
                            ]
                        || source_analysis_id.is_none()
                        || target_analysis_id.is_none()
                        || source_analysis_id == target_analysis_id
                        || !correspondence_matches
                        || !correspondence_analyses_match
                        || !graph_result_ids.insert(region_match_id.as_str())
                    {
                        return Err(invalid("invalid region match inputs or result ID"));
                    }
                    None
                }
                Transformation::CreateSpectralMorph {
                    region_match_id,
                    morph_amount,
                    ..
                } => {
                    let source_analysis_id =
                        node.inputs
                            .first()
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    let target_analysis_id =
                        node.inputs
                            .get(1)
                            .and_then(|input| match &self.nodes[input].operation {
                                Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                _ => None,
                            });
                    let region_match_node =
                        node.inputs.get(2).and_then(|input| self.nodes.get(input));
                    let region_match_matches = region_match_node.is_some_and(|candidate| {
                        matches!(
                            &candidate.operation,
                            Transformation::CreateRegionMatch {
                                region_match_id: candidate_id,
                                ..
                            } if candidate_id == region_match_id
                        )
                    });
                    let region_match_analyses_match = region_match_node.is_some_and(|candidate| {
                        candidate.inputs.len() == 3
                            && source_analysis_id.is_some()
                            && target_analysis_id.is_some()
                            && candidate.inputs.first().and_then(|input| {
                                match &self.nodes[input].operation {
                                    Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                    _ => None,
                                }
                            }) == source_analysis_id
                            && candidate.inputs.get(1).and_then(|input| {
                                match &self.nodes[input].operation {
                                    Transformation::Source { analysis_id, .. } => Some(analysis_id),
                                    _ => None,
                                }
                            }) == target_analysis_id
                    });
                    if !node.enabled
                        || node.output_kind != MaterialKind::Temporal
                        || input_kinds
                            != [
                                MaterialKind::Temporal,
                                MaterialKind::Temporal,
                                MaterialKind::RegionMatch,
                            ]
                        || source_analysis_id.is_none()
                        || target_analysis_id.is_none()
                        || source_analysis_id == target_analysis_id
                        || !region_match_matches
                        || !region_match_analyses_match
                        || !morph_amount.is_finite()
                        || !(0.0..=1.0).contains(morph_amount)
                    {
                        return Err(invalid("invalid spectral morph inputs or parameters"));
                    }
                    None
                }
                operation => {
                    if matches!(
                        node.output_kind,
                        MaterialKind::Correspondence | MaterialKind::RegionMatch
                    ) || input_kinds.iter().any(|kind| {
                        matches!(
                            kind,
                            MaterialKind::Correspondence | MaterialKind::RegionMatch
                        )
                    }) {
                        return Err(invalid(
                            "relationship outputs require a relationship operation",
                        ));
                    }
                    if input_kind != Some(node.output_kind) {
                        return Err(invalid("transform input and output kinds must match"));
                    }
                    match operation {
                        Transformation::Transpose {
                            unit,
                            amount,
                            selection_id,
                            ..
                        } => {
                            if !amount.is_finite()
                                || (*unit == TransposeUnit::Ratio && *amount <= 0.0)
                            {
                                return Err(invalid("invalid transposition amount"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::FrequencyTransform {
                            mode, selection_id, ..
                        } => {
                            let valid = match mode {
                                FrequencyTransformMode::Additive { delta_hz } => {
                                    delta_hz.is_finite()
                                }
                                FrequencyTransformMode::Multiplicative { ratio } => {
                                    positive(*ratio)
                                }
                                FrequencyTransformMode::MultiplicativeAroundPivot {
                                    ratio,
                                    pivot_hz,
                                } => positive(*ratio) && nonnegative(*pivot_hz),
                                FrequencyTransformMode::Exponential { exponent, pivot_hz } => {
                                    positive(*exponent) && nonnegative(*pivot_hz)
                                }
                                FrequencyTransformMode::Invert { pivot_hz } => positive(*pivot_hz),
                            };
                            if !valid {
                                return Err(invalid("invalid frequency transform parameters"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::HarmonicStretch {
                            fundamental_hz,
                            ratio,
                            selection_id,
                            ..
                        } => {
                            if !positive(*fundamental_hz) || !positive(*ratio) {
                                return Err(invalid("invalid harmonic stretch parameters"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::ExtractRegion {
                            time_start_seconds,
                            time_end_seconds,
                            min_frequency_hz,
                            max_frequency_hz,
                            ..
                        } => {
                            if !time_start_seconds.is_finite()
                                || !time_end_seconds.is_finite()
                                || time_start_seconds > time_end_seconds
                                || !nonnegative(*min_frequency_hz)
                                || !nonnegative(*max_frequency_hz)
                                || min_frequency_hz > max_frequency_hz
                            {
                                return Err(invalid("invalid spectral region bounds"));
                            }
                            None
                        }
                        Transformation::Gain {
                            multiplier,
                            selection_id,
                            ..
                        } => {
                            if !nonnegative(*multiplier) {
                                return Err(invalid("invalid gain"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::Filter { selection_id, .. } => Some(selection_id),
                        Transformation::Quantize {
                            base_hz,
                            period_ratio,
                            degrees_cents,
                            selection_id,
                            ..
                        } => {
                            let period = 1200.0 * period_ratio.log2();
                            if !positive(*base_hz)
                                || !period_ratio.is_finite()
                                || *period_ratio <= 1.0
                                || degrees_cents.first() != Some(&0.0)
                                || degrees_cents
                                    .iter()
                                    .any(|d| !nonnegative(*d) || *d >= period)
                                || degrees_cents.windows(2).any(|pair| pair[0] >= pair[1])
                            {
                                return Err(invalid("invalid quantization scale"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::QuantizeToScale {
                            root_frequency_hz,
                            tolerance_cents,
                            selection_id,
                            ..
                        } => {
                            if !positive(*root_frequency_hz) || !nonnegative(*tolerance_cents) {
                                return Err(invalid("invalid scale quantization parameters"));
                            }
                            selection_id.as_ref()
                        }
                        Transformation::SetFrequency {
                            frequency_hz,
                            selection_id,
                            ..
                        } => {
                            if !positive(*frequency_hz) {
                                return Err(invalid("invalid frequency"));
                            }
                            Some(selection_id)
                        }
                        Transformation::SetAmplitude {
                            amplitude,
                            selection_id,
                            ..
                        } => {
                            if !nonnegative(*amplitude) {
                                return Err(invalid("invalid amplitude"));
                            }
                            Some(selection_id)
                        }
                        Transformation::Source { .. }
                        | Transformation::Freeze { .. }
                        | Transformation::CreateCorrespondence { .. }
                        | Transformation::CreateRegionMatch { .. }
                        | Transformation::CreateSpectralMorph { .. } => {
                            return Err(invalid("unexpected structural operation"))
                        }
                    }
                }
            };
            if let Some(selection) = selection {
                let selection_data = selections
                    .iter()
                    .find(|candidate| &candidate.id == selection)
                    .ok_or_else(|| GraphError::MissingSelection {
                        node: id.clone(),
                        selection: selection.clone(),
                    })?;
                let mut ancestor = node.inputs.first();
                let mut found = false;
                while let Some(ancestor_id) = ancestor {
                    if ancestor_id == &selection_data.anchor_node_id {
                        found = true;
                        break;
                    }
                    ancestor = self
                        .nodes
                        .get(ancestor_id)
                        .and_then(|parent| parent.inputs.first());
                }
                if !found {
                    return Err(invalid("selection anchor is not an input ancestor"));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn nonnegative(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

pub(crate) fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_cycle() {
        let (mut session, _) = crate::session::tests::example();
        session.nodes[0].inputs = vec![session.nodes[2].id.clone()];
        assert_eq!(
            TransformationGraph::new(&session.nodes).expect_err("cycle"),
            GraphError::Cycle
        );
    }

    #[test]
    fn rejects_missing_input() {
        let (mut session, _) = crate::session::tests::example();
        session.nodes[1].inputs = vec![NodeId::new("missing").expect("ID")];
        assert!(matches!(
            TransformationGraph::new(&session.nodes),
            Err(GraphError::MissingInput { .. })
        ));
    }

    #[test]
    fn rejects_invalid_ratio() {
        let (mut session, _) = crate::session::tests::example();
        session.nodes[2].operation = Transformation::Transpose {
            unit: TransposeUnit::Ratio,
            amount: 0.0,
            selection_id: None,
            extensions: Extensions::new(),
        };
        assert!(TransformationGraph::new(&session.nodes)
            .expect("graph")
            .validate(&session.analyses, &session.selections)
            .is_err());
    }

    #[test]
    fn rejects_selection_anchor_on_descendant() {
        let (mut session, _) = crate::session::tests::example();
        session.selections[0].anchor_node_id = session.nodes[2].id.clone();
        assert!(TransformationGraph::new(&session.nodes)
            .expect("graph")
            .validate(&session.analyses, &session.selections)
            .is_err());
    }

    #[test]
    fn rejects_wrong_input_kind() {
        let (mut session, _) = crate::session::tests::example();
        session.nodes[1].output_kind = MaterialKind::Temporal;
        assert!(TransformationGraph::new(&session.nodes)
            .expect("graph")
            .validate(&session.analyses, &session.selections)
            .is_err());
    }

    macro_rules! rejects_invalid_graph {
        ($name:ident, $change:expr, $message:literal) => {
            #[test]
            fn $name() {
                let (mut session, _) = crate::session::tests::example();
                ($change)(&mut session);
                let result = TransformationGraph::new(&session.nodes)
                    .and_then(|graph| graph.validate(&session.analyses, &session.selections));
                let error = result.expect_err("invalid graph");
                assert!(error.to_string().contains($message), "{error}");
            }
        };
    }

    rejects_invalid_graph!(
        rejects_missing_analysis,
        |s: &mut Session| {
            if let Transformation::Source { analysis_id, .. } = &mut s.nodes[0].operation {
                *analysis_id = AnalysisId::new("missing").unwrap();
            }
        },
        "missing analysis"
    );
    rejects_invalid_graph!(
        rejects_missing_selection,
        |s: &mut Session| {
            if let Transformation::Transpose { selection_id, .. } = &mut s.nodes[2].operation {
                *selection_id = Some(SelectionId::new("missing").unwrap());
            }
        },
        "missing selection"
    );
    rejects_invalid_graph!(
        rejects_disabled_source,
        |s: &mut Session| s.nodes[0].enabled = false,
        "source must be enabled"
    );
    rejects_invalid_graph!(
        rejects_disabled_freeze,
        |s: &mut Session| s.nodes[1].enabled = false,
        "invalid freeze"
    );
    rejects_invalid_graph!(
        rejects_unknown_node_version,
        |s: &mut Session| s.nodes[2].kind_version = 2,
        "unsupported node version"
    );
    rejects_invalid_graph!(
        rejects_multiple_inputs_to_unary_transform,
        |s: &mut Session| {
            let source = s.nodes[0].id.clone();
            s.nodes[2].inputs.push(source);
        },
        "expected at most one input"
    );
    rejects_invalid_graph!(
        rejects_negative_gain,
        |s: &mut Session| s.nodes[2].operation = Transformation::Gain {
            multiplier: -1.0,
            selection_id: None,
            extensions: Extensions::new(),
        },
        "invalid gain"
    );
    rejects_invalid_graph!(
        rejects_negative_set_frequency,
        |s: &mut Session| s.nodes[2].operation = Transformation::SetFrequency {
            frequency_hz: 0.0,
            selection_id: s.selections[0].id.clone(),
            extensions: Extensions::new(),
        },
        "invalid frequency"
    );
    rejects_invalid_graph!(
        rejects_quantize_duplicate_degrees,
        |s: &mut Session| s.nodes[2].operation = Transformation::Quantize {
            base_hz: 440.0,
            period_ratio: 2.0,
            degrees_cents: vec![0.0, 0.0],
            tie: TieRule::Lower,
            selection_id: None,
            extensions: Extensions::new(),
        },
        "invalid quantization scale"
    );
    rejects_invalid_graph!(
        rejects_quantize_degree_outside_period,
        |s: &mut Session| s.nodes[2].operation = Transformation::Quantize {
            base_hz: 440.0,
            period_ratio: 2.0,
            degrees_cents: vec![0.0, 1200.0],
            tie: TieRule::Lower,
            selection_id: None,
            extensions: Extensions::new(),
        },
        "invalid quantization scale"
    );
}
