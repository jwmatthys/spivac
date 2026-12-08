use crate::domain::*;
use crate::graph::{nonnegative, positive, GraphError, TransformationGraph};
use serde::de::{DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

mod source;
pub use source::{LinkedSourceStatus, RelinkResult, SourceAccessError};

pub(crate) const MAX_ANALYSIS_CHUNK_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 100_000;

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("invalid session: {0}")]
    Validation(String),
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid transformation graph: {0}")]
    Graph(#[from] GraphError),
    #[error("session I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("session archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("analysis asset: {0}")]
    Analysis(#[from] crate::analysis::AnalysisError),
    #[error("{0}")]
    Snapshot(#[from] crate::analysis::SnapshotError),
}

pub trait Validate {
    fn validate(&self) -> Result<(), SessionError>;
}

fn invalid(message: impl Into<String>) -> SessionError {
    SessionError::Validation(message.into())
}

fn unique<T: Ord>(values: impl IntoIterator<Item = T>, name: &str) -> Result<(), SessionError> {
    let mut seen = BTreeSet::new();
    for value in values {
        if !seen.insert(value) {
            return Err(invalid(format!("duplicate {name}")));
        }
    }
    Ok(())
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn valid_entry_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', '\0', ':'])
        && path
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

impl Validate for Session {
    fn validate(&self) -> Result<(), SessionError> {
        if self.format != "spivac-session" || self.version.major != 1 || self.version.minor != 0 {
            return Err(invalid("unsupported session format or version"));
        }
        let object_ids: Vec<_> = std::iter::once(self.session.id.as_str())
            .chain(self.sources.iter().map(|x| x.id.as_str()))
            .chain(self.analyses.iter().map(|x| x.id.as_str()))
            .chain(self.nodes.iter().map(|x| x.id.as_str()))
            .chain(self.selections.iter().map(|x| x.id.as_str()))
            .chain(self.layer_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.project_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.workspace_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.commands.iter().map(|x| x.id.as_str()))
            .collect();
        unique(
            object_ids
                .iter()
                .copied()
                .chain(self.correspondence_sets.iter().map(|set| set.id.as_str()))
                .chain(self.region_matches.iter().map(|region| region.id.as_str())),
            "global object ID",
        )?;
        for node in &self.nodes {
            match &node.operation {
                Transformation::CreateCorrespondence {
                    correspondence_set_id,
                    ..
                } if object_ids.contains(&correspondence_set_id.as_str()) => {
                    return Err(invalid(format!(
                        "correspondence set ID {correspondence_set_id} collides with another object"
                    )));
                }
                Transformation::CreateRegionMatch {
                    region_match_id, ..
                } if object_ids.contains(&region_match_id.as_str()) => {
                    return Err(invalid(format!(
                        "region match ID {region_match_id} collides with another object"
                    )));
                }
                _ => {}
            }
        }
        if self.project_revisions.is_empty() || self.workspace_revisions.is_empty() {
            return Err(invalid(
                "session must contain a project and workspace revision",
            ));
        }
        let mut asset_paths = BTreeSet::new();
        for source in &self.sources {
            if source.sample_rate_hz == 0
                || !valid_integer(source.sample_rate_hz)
                || source.channels == 0
                || !valid_integer(source.channels)
                || !valid_integer(source.duration_samples)
                || !valid_sha256(&source.sha256)
            {
                return Err(invalid(format!("invalid source {}", source.id)));
            }
            match &source.location {
                SourceLocation::Embedded {
                    path, byte_length, ..
                } => {
                    if !valid_entry_path(path)
                        || !path.starts_with(&format!("audio/{}/", source.id))
                        || !valid_integer(*byte_length)
                        || !asset_paths.insert(path.clone())
                    {
                        return Err(invalid(format!("invalid embedded source {}", source.id)));
                    }
                }
                SourceLocation::Relative { uri, .. } => {
                    source::validate_relative_uri(uri).map_err(|error| {
                        invalid(format!(
                            "invalid relative source URI for {}: {error}",
                            source.id
                        ))
                    })?;
                }
                SourceLocation::AbsoluteFile { uri, .. } => {
                    source::validate_absolute_uri(uri).map_err(|error| {
                        invalid(format!("invalid file URI for {}: {error}", source.id))
                    })?;
                }
            }
        }
        for analysis in &self.analyses {
            if !self
                .sources
                .iter()
                .any(|source| source.id == analysis.source_id)
                || analysis.backend.id.is_empty()
                || analysis.backend.version.is_empty()
                || analysis.amplitude_convention.is_empty()
                || analysis.timing.sample_rate_hz == 0
                || !valid_integer(analysis.timing.sample_rate_hz)
                || !valid_integer(analysis.frame_count)
                || analysis
                    .timing
                    .source_offset_seconds
                    .is_some_and(|x| !x.is_finite())
            {
                return Err(invalid(format!("invalid analysis {}", analysis.id)));
            }
            unique(analysis.track_ids.iter(), "analysis track ID")?;
            let mut next = 0u64;
            for chunk in &analysis.chunks {
                if chunk.first_frame != next
                    || chunk.frame_count == 0
                    || !valid_integer(chunk.byte_length)
                    || chunk.byte_length > MAX_ANALYSIS_CHUNK_BYTES
                    || !valid_sha256(&chunk.sha256)
                    || !valid_entry_path(&chunk.path)
                    || !chunk
                        .path
                        .starts_with(&format!("analyses/{}/", analysis.id))
                    || !asset_paths.insert(chunk.path.clone())
                {
                    return Err(invalid(format!(
                        "invalid chunk {} (maximum size is {MAX_ANALYSIS_CHUNK_BYTES} bytes)",
                        chunk.path
                    )));
                }
                next = next
                    .checked_add(chunk.frame_count)
                    .ok_or_else(|| invalid("chunk frame range overflow"))?;
                if !valid_integer(next) {
                    return Err(invalid("chunk frame range exceeds format limit"));
                }
            }
            if next != analysis.frame_count {
                return Err(invalid(format!(
                    "analysis {} chunk coverage mismatch",
                    analysis.id
                )));
            }
        }
        let graph = TransformationGraph::new(&self.nodes)?;
        graph.validate(&self.analyses, &self.selections)?;
        self.validate_correspondence_sets(&graph)?;
        self.validate_region_matches()?;
        for selection in &self.selections {
            if graph.get(&selection.anchor_node_id).is_none() {
                return Err(invalid(format!(
                    "selection {} has missing anchor",
                    selection.id
                )));
            }
            match &selection.definition {
                SelectionDefinition::Captured { members, .. } => {
                    unique(
                        members.iter().map(|member| match member {
                            ElementRef::Observation {
                                analysis_id,
                                observation_id,
                                ..
                            } => ("observation", analysis_id.as_str(), observation_id.as_str()),
                            ElementRef::Track {
                                analysis_id,
                                track_id,
                                ..
                            } => ("track", analysis_id.as_str(), track_id.as_str()),
                        }),
                        "selection member",
                    )?;
                    for member in members {
                        match member {
                            ElementRef::Observation { analysis_id, .. }
                                if selection.domain == SelectionDomain::Observations
                                    && self.analyses.iter().any(|a| &a.id == analysis_id) => {}
                            ElementRef::Track {
                                analysis_id,
                                track_id,
                                ..
                            } if selection.domain == SelectionDomain::Tracks
                                && self.analyses.iter().any(|a| {
                                    &a.id == analysis_id && a.track_ids.contains(track_id)
                                }) => {}
                            _ => {
                                return Err(invalid(format!(
                                    "invalid selection member in {}",
                                    selection.id
                                )))
                            }
                        }
                    }
                }
                SelectionDefinition::Live { rule, .. } => {
                    if selection.domain != SelectionDomain::Observations || !valid_rule(rule) {
                        return Err(invalid(format!("invalid live rule in {}", selection.id)));
                    }
                }
            }
        }
        for layer in &self.layer_revisions {
            if graph.get(&layer.output_node_id).is_none()
                || graph.get(&layer.baseline_node_id).is_none()
            {
                return Err(invalid(format!(
                    "layer {} references missing graph node",
                    layer.id
                )));
            }
        }
        for project in &self.project_revisions {
            unique(project.source_ids.iter(), "project source")?;
            unique(project.analysis_ids.iter(), "project analysis")?;
            unique(project.layer_revision_ids.iter(), "project layer revision")?;
            unique(project.selection_ids.iter(), "project selection")?;
            if project
                .source_ids
                .iter()
                .any(|id| !self.sources.iter().any(|item| &item.id == id))
                || project
                    .analysis_ids
                    .iter()
                    .any(|id| !self.analyses.iter().any(|item| &item.id == id))
                || project
                    .selection_ids
                    .iter()
                    .any(|id| !self.selections.iter().any(|item| &item.id == id))
            {
                return Err(invalid(format!(
                    "project {} has missing references",
                    project.id
                )));
            }
            let mut logical_layers = BTreeSet::new();
            for id in &project.layer_revision_ids {
                let layer = self
                    .layer_revisions
                    .iter()
                    .find(|layer| &layer.id == id)
                    .ok_or_else(|| invalid(format!("missing layer revision {id}")))?;
                if !logical_layers.insert(&layer.layer_id) {
                    return Err(invalid(format!(
                        "duplicate logical layer in project {}",
                        project.id
                    )));
                }
            }
        }
        for workspace in &self.workspace_revisions {
            if !self
                .project_revisions
                .iter()
                .any(|p| p.id == workspace.project_revision_id)
            {
                return Err(invalid(format!(
                    "workspace {} has missing project",
                    workspace.id
                )));
            }
            unique(workspace.branches.iter().map(|b| &b.id), "branch ID")?;
            unique(workspace.branches.iter().map(|b| &b.name), "branch name")?;
            for branch in &workspace.branches {
                if !self
                    .project_revisions
                    .iter()
                    .any(|p| p.id == branch.head_project_revision_id)
                {
                    return Err(invalid(format!("branch {} has missing head", branch.id)));
                }
            }
            if let Some(active) = &workspace.active_branch_id {
                if !workspace.branches.iter().any(|b| {
                    &b.id == active && b.head_project_revision_id == workspace.project_revision_id
                }) {
                    return Err(invalid(format!(
                        "workspace {} has invalid active branch",
                        workspace.id
                    )));
                }
            }
            for slot in [&workspace.comparison_slots.a, &workspace.comparison_slots.b]
                .into_iter()
                .flatten()
            {
                let project = self
                    .project_revisions
                    .iter()
                    .find(|p| p.id == slot.project_revision_id)
                    .ok_or_else(|| invalid("comparison slot has missing project"))?;
                let layer = self
                    .layer_revisions
                    .iter()
                    .find(|l| l.id == slot.layer_revision_id)
                    .ok_or_else(|| invalid("comparison slot has missing layer"))?;
                if !project.layer_revision_ids.contains(&layer.id)
                    || layer.output_node_id != slot.output_node_id
                {
                    return Err(invalid(
                        "comparison slot does not match project layer output",
                    ));
                }
            }
        }
        self.validate_history()?;
        if let Some(playback) = &self.playback {
            let workspace = self
                .workspace_revisions
                .iter()
                .find(|w| w.id == self.history.current_workspace)
                .ok_or_else(|| invalid("missing current workspace"))?;
            let project = self
                .project_revisions
                .iter()
                .find(|p| p.id == workspace.project_revision_id)
                .ok_or_else(|| invalid("missing current project"))?;
            if !nonnegative(playback.cursor_seconds)
                || !positive(playback.speed)
                || playback.loop_range.as_ref().is_some_and(|r| {
                    !nonnegative(r.start_seconds)
                        || !r.end_seconds.is_finite()
                        || r.end_seconds <= r.start_seconds
                })
                || playback
                    .source_id
                    .as_ref()
                    .is_some_and(|id| !project.source_ids.contains(id))
                || playback.layer_id.as_ref().is_some_and(|id| {
                    !project.layer_revision_ids.iter().any(|lr| {
                        self.layer_revisions
                            .iter()
                            .any(|layer| &layer.id == lr && &layer.layer_id == id)
                    })
                })
            {
                return Err(invalid("invalid playback state"));
            }
            match playback.mode {
                PlaybackMode::Original if playback.source_id.is_none() => {
                    return Err(invalid("original playback requires source"))
                }
                PlaybackMode::Frozen | PlaybackMode::Trajectory if playback.layer_id.is_none() => {
                    return Err(invalid("spectral playback requires layer"))
                }
                PlaybackMode::OriginalPlusTransformed
                    if playback.source_id.is_none() || playback.layer_id.is_none() =>
                {
                    return Err(invalid("mixed playback requires source and layer"));
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl Session {
    fn validate_region_matches(&self) -> Result<(), SessionError> {
        for node in &self.nodes {
            match &node.operation {
                Transformation::CreateRegionMatch {
                    correspondence_set_id,
                    ..
                } if !self
                    .correspondence_sets
                    .iter()
                    .any(|set| &set.id == correspondence_set_id) =>
                {
                    return Err(invalid(format!(
                        "region match node {} references missing correspondence set {}",
                        node.id, correspondence_set_id
                    )));
                }
                Transformation::CreateSpectralMorph {
                    region_match_id, ..
                } if !self
                    .region_matches
                    .iter()
                    .any(|region_match| &region_match.id == region_match_id) =>
                {
                    return Err(invalid(format!(
                        "spectral morph node {} references missing region match {}",
                        node.id, region_match_id
                    )));
                }
                _ => {}
            }
        }

        for region_match in &self.region_matches {
            if region_match.source_analysis_id == region_match.target_analysis_id
                || !valid_integer(region_match.matched_track_count)
                || !valid_integer(region_match.unmatched_source_track_count)
                || !valid_integer(region_match.unmatched_target_track_count)
                || !region_match.statistics.matched_duration_seconds.is_finite()
                || region_match.statistics.matched_duration_seconds < 0.0
                || !valid_integer(region_match.statistics.matched_observation_count)
            {
                return Err(invalid(format!("invalid region match {}", region_match.id)));
            }
            let source_analysis = self
                .analyses
                .iter()
                .find(|analysis| analysis.id == region_match.source_analysis_id)
                .ok_or_else(|| {
                    invalid(format!(
                        "region match {} references missing source analysis {}",
                        region_match.id, region_match.source_analysis_id
                    ))
                })?;
            let target_analysis = self
                .analyses
                .iter()
                .find(|analysis| analysis.id == region_match.target_analysis_id)
                .ok_or_else(|| {
                    invalid(format!(
                        "region match {} references missing target analysis {}",
                        region_match.id, region_match.target_analysis_id
                    ))
                })?;
            let correspondence_set = self
                .correspondence_sets
                .iter()
                .find(|set| set.id == region_match.correspondence_set_id)
                .ok_or_else(|| {
                    invalid(format!(
                        "region match {} references missing correspondence set {}",
                        region_match.id, region_match.correspondence_set_id
                    ))
                })?;
            if correspondence_set.correspondence.source_analysis_id
                != region_match.source_analysis_id
                || correspondence_set.correspondence.target_analysis_id
                    != region_match.target_analysis_id
            {
                return Err(invalid(format!(
                    "region match {} analyses do not match its correspondence set",
                    region_match.id
                )));
            }
            let operation_node = self.nodes.iter().find(|node| {
                matches!(
                    &node.operation,
                    Transformation::CreateRegionMatch {
                        region_match_id,
                        ..
                    } if region_match_id == &region_match.id
                )
            });
            let operation_node = operation_node.ok_or_else(|| {
                invalid(format!(
                    "region match {} has no creating graph node",
                    region_match.id
                ))
            })?;
            let Transformation::CreateRegionMatch {
                correspondence_set_id,
                ..
            } = &operation_node.operation
            else {
                unreachable!("matched region match node operation")
            };
            if correspondence_set_id != &region_match.correspondence_set_id {
                return Err(invalid(format!(
                    "region match {} does not match its graph operation",
                    region_match.id
                )));
            }

            unique(
                region_match
                    .track_correspondences
                    .iter()
                    .map(|matched| &matched.source_track_id),
                "region match source track",
            )?;
            unique(
                region_match
                    .track_correspondences
                    .iter()
                    .map(|matched| &matched.target_track_id),
                "region match target track",
            )?;
            if region_match.track_correspondences.len()
                != correspondence_set.correspondence.matches.len()
                || region_match
                    .track_correspondences
                    .iter()
                    .zip(&correspondence_set.correspondence.matches)
                    .any(|(region_ref, track_match)| {
                        region_ref.source_track_id != track_match.source_track_id
                            || region_ref.target_track_id != track_match.target_track_id
                    })
            {
                return Err(invalid(format!(
                    "region match {} track references do not match its correspondence set",
                    region_match.id
                )));
            }

            let matched_count = u64::try_from(region_match.track_correspondences.len())
                .map_err(|_| invalid("region match track count exceeds format limit"))?;
            let source_track_count = u64::try_from(source_analysis.track_ids.len())
                .map_err(|_| invalid("source analysis track count exceeds format limit"))?;
            let target_track_count = u64::try_from(target_analysis.track_ids.len())
                .map_err(|_| invalid("target analysis track count exceeds format limit"))?;
            let unmatched_source_track_count = source_track_count
                .checked_sub(matched_count)
                .ok_or_else(|| invalid("matched track count exceeds source track count"))?;
            let unmatched_target_track_count = target_track_count
                .checked_sub(matched_count)
                .ok_or_else(|| invalid("matched track count exceeds target track count"))?;
            if region_match.matched_track_count != matched_count
                || region_match.unmatched_source_track_count != unmatched_source_track_count
                || region_match.unmatched_target_track_count != unmatched_target_track_count
            {
                return Err(invalid(format!(
                    "region match {} track counts are inconsistent",
                    region_match.id
                )));
            }
            let no_matches = matched_count == 0;
            if region_match
                .statistics
                .average_frequency_difference_hz
                .is_some_and(|value| !nonnegative(value))
                || region_match
                    .statistics
                    .average_duration_ratio
                    .is_some_and(|value| !value.is_finite() || value < 1.0)
                || no_matches
                    != (region_match
                        .statistics
                        .average_frequency_difference_hz
                        .is_none()
                        && region_match.statistics.average_duration_ratio.is_none())
                || (no_matches
                    && (region_match.statistics.matched_duration_seconds != 0.0
                        || region_match.statistics.matched_observation_count != 0))
                || (!no_matches && region_match.statistics.matched_observation_count == 0)
            {
                return Err(invalid(format!(
                    "region match {} has invalid statistics",
                    region_match.id
                )));
            }
        }

        Ok(())
    }

    fn validate_correspondence_sets(
        &self,
        graph: &TransformationGraph,
    ) -> Result<(), SessionError> {
        for set in &self.correspondence_sets {
            let correspondence = &set.correspondence;
            if correspondence.source_analysis_id == correspondence.target_analysis_id
                || !nonnegative(set.max_mean_frequency_difference_hz)
                || !set.max_duration_ratio.is_finite()
                || set.max_duration_ratio < 1.0
            {
                return Err(invalid(format!("invalid correspondence set {}", set.id)));
            }
            let source_analysis = self
                .analyses
                .iter()
                .find(|analysis| analysis.id == correspondence.source_analysis_id)
                .ok_or_else(|| {
                    invalid(format!(
                        "correspondence set {} references missing source analysis {}",
                        set.id, correspondence.source_analysis_id
                    ))
                })?;
            let target_analysis = self
                .analyses
                .iter()
                .find(|analysis| analysis.id == correspondence.target_analysis_id)
                .ok_or_else(|| {
                    invalid(format!(
                        "correspondence set {} references missing target analysis {}",
                        set.id, correspondence.target_analysis_id
                    ))
                })?;
            let operation_node = self.nodes.iter().find(|node| {
                matches!(
                    &node.operation,
                    Transformation::CreateCorrespondence {
                        correspondence_set_id,
                        ..
                    } if correspondence_set_id == &set.id
                )
            });
            let operation_node = operation_node.ok_or_else(|| {
                invalid(format!(
                    "correspondence set {} has no creating graph node",
                    set.id
                ))
            })?;
            let Transformation::CreateCorrespondence {
                max_mean_frequency_difference_hz,
                max_duration_ratio,
                ..
            } = &operation_node.operation
            else {
                unreachable!("matched correspondence node operation")
            };
            let source_node = operation_node
                .inputs
                .first()
                .and_then(|id| graph.get(id))
                .ok_or_else(|| {
                    invalid(format!("correspondence set {} has no source node", set.id))
                })?;
            let target_node = operation_node
                .inputs
                .get(1)
                .and_then(|id| graph.get(id))
                .ok_or_else(|| {
                    invalid(format!("correspondence set {} has no target node", set.id))
                })?;
            let source_id = match &source_node.operation {
                Transformation::Source { analysis_id, .. } => analysis_id,
                _ => return Err(invalid(format!("invalid source node for set {}", set.id))),
            };
            let target_id = match &target_node.operation {
                Transformation::Source { analysis_id, .. } => analysis_id,
                _ => return Err(invalid(format!("invalid target node for set {}", set.id))),
            };
            if source_id != &correspondence.source_analysis_id
                || target_id != &correspondence.target_analysis_id
                || max_mean_frequency_difference_hz != &set.max_mean_frequency_difference_hz
                || max_duration_ratio != &set.max_duration_ratio
            {
                return Err(invalid(format!(
                    "correspondence set {} does not match its graph operation",
                    set.id
                )));
            }

            unique(
                correspondence
                    .matches
                    .iter()
                    .map(|matched| &matched.source_track_id),
                "source correspondence track",
            )?;
            unique(
                correspondence
                    .matches
                    .iter()
                    .map(|matched| &matched.target_track_id),
                "target correspondence track",
            )?;
            for matched in &correspondence.matches {
                if !source_analysis.track_ids.contains(&matched.source_track_id)
                    || !target_analysis.track_ids.contains(&matched.target_track_id)
                    || !matched.confidence_score.is_finite()
                    || !(0.0..=1.0).contains(&matched.confidence_score)
                {
                    return Err(invalid(format!(
                        "invalid track match in correspondence set {}",
                        set.id
                    )));
                }
            }
        }
        Ok(())
    }

    fn validate_history(&self) -> Result<(), SessionError> {
        if !self
            .workspace_revisions
            .iter()
            .any(|w| w.id == self.history.current_workspace)
        {
            return Err(invalid("history has missing current workspace"));
        }
        let mut incoming = BTreeSet::new();
        let mut edges = BTreeMap::new();
        for command in &self.commands {
            if command.kind.is_empty()
                || command.kind_version == 0
                || !valid_integer(command.kind_version)
                || command.before_workspace_id == command.after_workspace_id
                || !self
                    .workspace_revisions
                    .iter()
                    .any(|w| w.id == command.before_workspace_id)
                || !self
                    .workspace_revisions
                    .iter()
                    .any(|w| w.id == command.after_workspace_id)
                || !incoming.insert(&command.after_workspace_id)
            {
                return Err(invalid(format!("invalid command {}", command.id)));
            }
            edges.insert(&command.after_workspace_id, &command.before_workspace_id);
        }
        for workspace in &self.workspace_revisions {
            let mut seen = BTreeSet::new();
            let mut current = &workspace.id;
            while let Some(previous) = edges.get(current) {
                if !seen.insert(current) {
                    return Err(invalid("workspace history contains cycle"));
                }
                current = previous;
            }
        }
        for (stack, undo) in [(&self.history.undo, true), (&self.history.redo, false)] {
            let mut current = &self.history.current_workspace;
            for id in stack.iter().rev() {
                let command =
                    self.commands.iter().find(|c| &c.id == id).ok_or_else(|| {
                        invalid(format!("history references missing command {id}"))
                    })?;
                if undo && &command.after_workspace_id == current {
                    current = &command.before_workspace_id;
                } else if !undo && &command.before_workspace_id == current {
                    current = &command.after_workspace_id;
                } else {
                    return Err(invalid("history path does not match current workspace"));
                }
            }
        }
        Ok(())
    }
}

fn valid_rule(rule: &SelectionRule) -> bool {
    match rule {
        SelectionRule::FrequencyRange {
            version,
            min_hz,
            max_hz,
            ..
        } => *version == 1 && nonnegative(*min_hz) && max_hz.is_finite() && max_hz >= min_hz,
        SelectionRule::AmplitudeThreshold {
            version,
            min_amplitude,
            ..
        } => *version == 1 && nonnegative(*min_amplitude),
        SelectionRule::TimeRange {
            version,
            start_seconds,
            end_seconds,
            ..
        } => {
            *version == 1
                && nonnegative(*start_seconds)
                && end_seconds.is_finite()
                && end_seconds >= start_seconds
        }
        SelectionRule::TopN { version, count, .. } => {
            *version == 1 && *count > 0 && valid_integer(*count)
        }
        SelectionRule::PaintedRegion {
            version, vertices, ..
        } => {
            *version == 1
                && vertices.len() >= 3
                && vertices.iter().all(|v| nonnegative(v[0]) && positive(v[1]))
        }
        SelectionRule::HarmonicParity {
            version,
            fundamental_hz,
            max_deviation_cents,
            ..
        } => *version == 1 && positive(*fundamental_hz) && nonnegative(*max_deviation_cents),
    }
}

struct UniqueValue(Value);

impl<'de> Deserialize<'de> for UniqueValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;
        impl<'de> Visitor<'de> for UniqueVisitor {
            type Value = UniqueValue;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON without duplicate object keys")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Bool(v)))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Number(v.into())))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Number(v.into())))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                Number::from_f64(v)
                    .map(|n| UniqueValue(Value::Number(n)))
                    .ok_or_else(|| E::custom("non-finite number"))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::String(v.into())))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::String(v)))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueValue(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(value) = seq.next_element::<UniqueValue>()? {
                    values.push(value.0);
                }
                Ok(UniqueValue(Value::Array(values)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut values = Map::new();
                while let Some((key, value)) = map.next_entry::<String, UniqueValue>()? {
                    if values.insert(key.clone(), value.0).is_some() {
                        return Err(serde::de::Error::custom(format!(
                            "duplicate JSON key {key}"
                        )));
                    }
                }
                Ok(UniqueValue(Value::Object(values)))
            }
        }
        deserializer.deserialize_any(UniqueVisitor)
    }
}

pub(crate) fn parse_unique_json<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, serde_json::Error> {
    let UniqueValue(value) = serde_json::from_slice(bytes)?;
    serde_json::from_value(value)
}

pub struct LoadedSession {
    pub session: Session,
    path: PathBuf,
    archive: Arc<Vec<u8>>,
}

impl LoadedSession {
    /// Capture the entire archive in memory. Reload to observe later disk changes.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        let snapshot = crate::analysis::read_archive_snapshot(path)?;
        let mut archive = ZipArchive::new(Cursor::new(snapshot.as_slice()))?;
        if archive.len() > MAX_ARCHIVE_ENTRIES {
            return Err(invalid(format!(
                "archive exceeds {MAX_ARCHIVE_ENTRIES} entries"
            )));
        }
        let mut names = BTreeSet::new();
        for index in 0..archive.len() {
            let file = archive.by_index(index)?;
            let name = file.name();
            if !valid_entry_path(name)
                || file.is_dir()
                || file.encrypted()
                || !matches!(
                    file.compression(),
                    CompressionMethod::Stored | CompressionMethod::Deflated
                )
                || !names.insert(name.to_owned())
            {
                return Err(invalid(format!(
                    "invalid or duplicate archive entry {name}"
                )));
            }
        }
        let manifest = archive.by_name("manifest.json")?;
        if manifest.size() > 64 * 1024 * 1024 {
            return Err(invalid("manifest exceeds 64 MiB limit"));
        }
        let mut bytes = Vec::new();
        manifest
            .take(64 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) || bytes.len() > 64 * 1024 * 1024 {
            return Err(invalid("invalid manifest encoding or size"));
        }
        let session: Session = parse_unique_json(&bytes)?;
        session.validate()?;
        for (asset, length, _) in required_assets(&session) {
            let file = archive.by_name(asset).map_err(|error| match error {
                zip::result::ZipError::FileNotFound => {
                    invalid(format!("missing required asset {asset}"))
                }
                other => SessionError::Archive(other),
            })?;
            if file.size() != length {
                return Err(invalid(format!("asset {asset} has wrong size")));
            }
        }
        drop(archive);
        Ok(Self {
            session,
            path: path.to_path_buf(),
            archive: snapshot,
        })
    }

    pub fn analysis_store(
        &self,
        id: &AnalysisId,
    ) -> Result<crate::analysis::AnalysisStore, SessionError> {
        let analysis = self
            .session
            .analyses
            .iter()
            .find(|analysis| &analysis.id == id)
            .ok_or_else(|| invalid(format!("missing analysis {id}")))?;
        Ok(crate::analysis::AnalysisStore::from_snapshot(
            Arc::new(analysis.clone()),
            Arc::clone(&self.archive),
        ))
    }

    pub fn assets(&self) -> ArchiveAssets {
        ArchiveAssets {
            archive: Arc::clone(&self.archive),
        }
    }
}

pub trait AssetSource {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError>;
}

pub struct ArchiveAssets {
    archive: Arc<Vec<u8>>,
}

impl AssetSource for ArchiveAssets {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError> {
        let mut archive = ZipArchive::new(Cursor::new(self.archive.as_slice()))?;
        let mut file = archive.by_name(name)?;
        std::io::copy(&mut file, output)?;
        Ok(())
    }
}

impl AssetSource for BTreeMap<String, Vec<u8>> {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError> {
        let bytes = self
            .get(name)
            .ok_or_else(|| invalid(format!("missing source asset {name}")))?;
        output.write_all(bytes)?;
        Ok(())
    }
}

struct LimitedAssetWriter<'a, W> {
    writer: &'a mut W,
    remaining: u64,
}

impl<W: Write> Write for LimitedAssetWriter<'_, W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if data.len() as u64 > self.remaining {
            return Err(std::io::Error::other("asset exceeds declared size"));
        }
        let written = self.writer.write(data)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.writer.flush()
    }
}

fn required_assets(session: &Session) -> Vec<(&str, u64, &str)> {
    let mut assets = Vec::new();
    for source in &session.sources {
        if let SourceLocation::Embedded {
            path, byte_length, ..
        } = &source.location
        {
            assets.push((path.as_str(), *byte_length, source.sha256.as_str()));
        }
    }
    for analysis in &session.analyses {
        for chunk in &analysis.chunks {
            assets.push((
                chunk.path.as_str(),
                chunk.byte_length,
                chunk.sha256.as_str(),
            ));
        }
    }
    assets
}

pub fn save(
    path: impl AsRef<Path>,
    session: &Session,
    assets: &impl AssetSource,
) -> Result<(), SessionError> {
    session.validate()?;
    let path = path.as_ref();
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    {
        let mut writer = ZipWriter::new(temporary.as_file_mut());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("manifest.json", options)?;
        serde_json::to_writer(&mut writer, session)?;
        for (name, length, _) in required_assets(session) {
            writer.start_file(name, options)?;
            let mut bounded = LimitedAssetWriter {
                writer: &mut writer,
                remaining: length,
            };
            assets.copy_asset(name, &mut bounded)?;
        }
        writer.finish()?;
    }
    temporary.as_file_mut().sync_all()?;
    let verified = LoadedSession::open(temporary.path())?;
    for (name, length, digest) in required_assets(session) {
        let mut archive = ZipArchive::new(File::open(temporary.path())?)?;
        let mut entry = archive.by_name(name)?;
        if entry.size() != length {
            return Err(invalid(format!("asset {name} has wrong size")));
        }
        let mut hasher = Sha256::new();
        let mut count = 0u64;
        let mut buffer = [0u8; 65536];
        loop {
            let read = entry.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            count = count
                .checked_add(read as u64)
                .ok_or_else(|| invalid("asset size overflow"))?;
            if count > length {
                return Err(invalid(format!("asset {name} exceeds declared size")));
            }
            hasher.update(&buffer[..read]);
        }
        if count != length || format!("{:x}", hasher.finalize()) != digest {
            return Err(invalid(format!(
                "asset {name} failed integrity verification"
            )));
        }
    }
    for analysis in &session.analyses {
        verified.analysis_store(&analysis.id)?.verify_all()?;
    }
    drop(verified);
    temporary
        .persist(path)
        .map_err(|error| SessionError::Io(error.error))?;
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/support/session_example.rs"]
mod session_example;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeMap;

    pub(crate) fn example() -> (Session, BTreeMap<String, Vec<u8>>) {
        let document = include_str!("../../../docs/SESSION_FILE_FORMAT.md");
        let (chunk, json) = session_example::documented_examples(document);
        let session = parse_unique_json(json.as_bytes()).expect("parse format example");
        let assets = BTreeMap::from([("analyses/an1/chunk-0.jsonl".into(), chunk.into_bytes())]);
        (session, assets)
    }

    pub(crate) fn two_chunks() -> (Session, BTreeMap<String, Vec<u8>>) {
        let (mut session, mut assets) = example();
        let first = &session.analyses[0].chunks[0];
        let mut frame: AnalysisFrame = parse_unique_json(&assets[&first.path]).expect("frame");
        frame.frame_index = 1;
        frame.sample_index = 48_000;
        frame.timestamp_seconds = 1.0;
        frame.observations[0].id = ObservationId::new("obs2").expect("ID");
        let mut bytes = serde_json::to_vec(&frame).expect("frame JSON");
        bytes.push(b'\n');
        let path = "analyses/an1/chunk-1.jsonl".to_string();
        session.analyses[0].chunks.push(ChunkDescriptor {
            path: path.clone(),
            first_frame: 1,
            frame_count: 1,
            byte_length: bytes.len() as u64,
            sha256: format!("{:x}", Sha256::digest(&bytes)),
            extensions: Extensions::new(),
        });
        session.analyses[0].frame_count = 2;
        assets.insert(path, bytes);
        (session, assets)
    }

    #[test]
    fn documented_manifest_is_valid() {
        let (session, _) = example();
        session.validate().expect("validate format example");
    }

    #[test]
    fn archive_snapshot_limit_rejects_oversize_with_actionable_error() {
        let directory = tempfile::tempdir().expect("directory");
        let path = directory.path().join("oversize.spivac");
        File::create(&path)
            .unwrap()
            .set_len(crate::analysis::MAX_ARCHIVE_SNAPSHOT_BYTES + 1)
            .unwrap();
        let error = match LoadedSession::open(path) {
            Ok(_) => panic!("oversized archive should fail"),
            Err(error) => error,
        };
        assert!(matches!(
            &error,
            SessionError::Snapshot(crate::analysis::SnapshotError::TooLarge {
                size,
                limit
            }) if *size == *limit + 1 && *limit == crate::analysis::MAX_ARCHIVE_SNAPSHOT_BYTES
        ));
        assert!(error.to_string().contains("in-memory snapshot limit"));
    }

    #[test]
    fn multi_chunk_analysis_round_trips_and_tracks_span_chunks() {
        let (session, assets) = two_chunks();
        let directory = tempfile::tempdir().expect("directory");
        let path = directory.path().join("multi.spivac");
        save(&path, &session, &assets).expect("save");
        let loaded = LoadedSession::open(path).expect("load");
        assert_eq!(loaded.session, session);
        let mut store = loaded
            .analysis_store(&session.analyses[0].id)
            .expect("store");
        assert_eq!(store.frame(1).expect("second frame").timestamp_seconds, 1.0);
        assert_eq!(
            store
                .track(&TrackId::new("track1").expect("track"))
                .expect("track")
                .len(),
            2
        );
    }

    #[test]
    fn missing_required_chunk_is_an_error() {
        let (session, mut assets) = two_chunks();
        assets.remove("analyses/an1/chunk-1.jsonl");
        let directory = tempfile::tempdir().expect("directory");
        assert!(save(directory.path().join("missing.spivac"), &session, &assets).is_err());
    }

    #[test]
    fn rejects_frame_sample_index_above_json_exact_integer_limit() {
        let (mut session, mut assets) = example();
        let path = session.analyses[0].chunks[0].path.clone();
        let mut frame: AnalysisFrame = parse_unique_json(&assets[&path]).expect("frame");
        frame.sample_index = 9_007_199_254_740_992;
        let mut bytes = serde_json::to_vec(&frame).expect("JSON");
        bytes.push(b'\n');
        let chunk = &mut session.analyses[0].chunks[0];
        chunk.byte_length = bytes.len() as u64;
        chunk.sha256 = format!("{:x}", Sha256::digest(&bytes));
        assets.insert(path, bytes);
        let directory = tempfile::tempdir().expect("directory");
        assert!(save(directory.path().join("invalid.spivac"), &session, &assets).is_err());
    }

    #[test]
    fn rejects_freeze_index_above_json_exact_integer_limit() {
        let (mut session, _) = example();
        if let Transformation::Freeze {
            resolved_frame_index,
            ..
        } = &mut session.nodes[1].operation
        {
            *resolved_frame_index = 9_007_199_254_740_992;
        } else {
            panic!("expected freeze");
        }
        assert!(session.validate().is_err());
    }

    #[test]
    fn duplicate_json_keys_are_rejected() {
        assert!(parse_unique_json::<Value>(br#"{"a":{"b":1,"b":2}}"#).is_err());
    }

    #[test]
    fn required_nullable_fields_cannot_be_omitted() {
        let (session, _) = example();
        let value = serde_json::to_value(session).expect("serialize");
        for (parent, field) in [
            ("", "playback"),
            ("/analyses/0/timing", "source_offset_seconds"),
            ("/nodes/2/params", "selection_id"),
            ("/workspace_revisions/0", "active_branch_id"),
            ("/workspace_revisions/0/comparison_slots", "A"),
            ("/workspace_revisions/0/comparison_slots", "B"),
            ("/playback", "source_id"),
            ("/playback", "layer_id"),
            ("/playback", "loop"),
            ("/playback", "comparison_side"),
        ] {
            let mut mutated = value.clone();
            mutated
                .pointer_mut(parent)
                .expect("object")
                .as_object_mut()
                .expect("map")
                .remove(field);
            assert!(
                parse_unique_json::<Session>(&serde_json::to_vec(&mutated).expect("JSON")).is_err(),
                "{parent}/{field}"
            );
        }
    }

    #[test]
    fn extension_values_survive_round_trip() {
        let (mut session, _) = example();
        session.extensions.insert(
            "org.example.feature".into(),
            serde_json::json!({"value": 4}),
        );
        session.nodes[0]
            .extensions
            .insert("org.example.node".into(), serde_json::json!({"label": "x"}));
        let bytes = serde_json::to_vec(&session).expect("serialize");
        let decoded: Session = parse_unique_json(&bytes).expect("deserialize");
        assert_eq!(decoded, session);
    }

    #[test]
    fn nested_extensions_survive_archive_round_trip() {
        let (session, assets) = example();
        let mut value = serde_json::to_value(session).expect("serialize");
        let extension = serde_json::json!({"org.example.feature": {"value": 4}});
        value["sources"][0]["location"]["extensions"] = extension.clone();
        value["nodes"][0]["params"]["extensions"] = extension.clone();
        value["selections"][0]["definition"]["extensions"] = extension.clone();
        value["selections"][0]["definition"]["members"][0]["extensions"] = extension;
        let session: Session =
            serde_json::from_value(value.clone()).expect("parse nested extensions");
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("extensions.spivac");
        save(&path, &session, &assets).expect("save");
        let loaded = LoadedSession::open(path).expect("load");
        assert_eq!(
            serde_json::to_value(loaded.session).expect("serialize"),
            value
        );
    }

    #[test]
    fn live_selection_rule_extensions_survive_round_trip() {
        let (session, _) = example();
        let mut value = serde_json::to_value(session).expect("serialize");
        value["selections"][0]["mode"] = serde_json::json!("live");
        value["selections"][0]["definition"] = serde_json::json!({
            "rule": {
                "kind": "top_n",
                "version": 1,
                "count": 1,
                "extensions": {"org.example.rule": [1, 2]}
            },
            "extensions": {"org.example.selection": true}
        });
        let session: Session = serde_json::from_value(value.clone()).expect("parse live selection");
        session.validate().expect("validate");
        assert_eq!(serde_json::to_value(session).expect("serialize"), value);
    }

    #[test]
    fn archive_round_trip_preserves_manifest_and_chunk() {
        let (session, assets) = example();
        let directory = tempfile::tempdir().expect("temporary directory");
        let first = directory.path().join("first.spivac");
        let second = directory.path().join("second.spivac");
        save(&first, &session, &assets).expect("save");
        let loaded = LoadedSession::open(&first).expect("load");
        assert_eq!(loaded.session, session);
        let mut store = loaded
            .analysis_store(&session.analyses[0].id)
            .expect("analysis");
        assert_eq!(
            store.frame(0).expect("frame").observations[0].frequency_hz,
            440.0
        );
        save(&second, &loaded.session, &loaded.assets()).expect("save loaded session");
        assert_eq!(
            LoadedSession::open(&second).expect("reload").session,
            session
        );
    }

    #[test]
    fn corrupt_asset_does_not_replace_existing_file() {
        let (session, mut assets) = example();
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("session.spivac");
        save(&path, &session, &assets).expect("initial save");
        let original = std::fs::read(&path).expect("read original");
        assets.get_mut("analyses/an1/chunk-0.jsonl").expect("chunk")[0] = b'X';
        assert!(save(&path, &session, &assets).is_err());
        assert_eq!(
            std::fs::read(path).expect("read preserved original"),
            original
        );
    }

    macro_rules! rejects_manifest_mutation {
        ($name:ident, $change:expr, $message:literal) => {
            #[test]
            fn $name() {
                let (mut session, _) = two_chunks();
                ($change)(&mut session);
                let error = session.validate().expect_err("invalid manifest");
                assert!(error.to_string().contains($message), "{error}");
            }
        };
    }

    rejects_manifest_mutation!(
        rejects_chunk_gap,
        |s: &mut Session| s.analyses[0].chunks[1].first_frame = 2,
        "invalid chunk"
    );
    rejects_manifest_mutation!(
        rejects_chunk_overlap,
        |s: &mut Session| s.analyses[0].chunks[1].first_frame = 0,
        "invalid chunk"
    );
    rejects_manifest_mutation!(
        rejects_out_of_order_chunks,
        |s: &mut Session| s.analyses[0].chunks.reverse(),
        "invalid chunk"
    );
    rejects_manifest_mutation!(
        rejects_missing_chunk_descriptor,
        |s: &mut Session| {
            s.analyses[0].chunks.pop();
        },
        "coverage mismatch"
    );
    rejects_manifest_mutation!(
        rejects_excessive_chunk_size,
        |s: &mut Session| s.analyses[0].chunks[0].byte_length = MAX_ANALYSIS_CHUNK_BYTES + 1,
        "maximum size"
    );
    rejects_manifest_mutation!(
        rejects_invalid_digest,
        |s: &mut Session| s.analyses[0].chunks[0].sha256 = "not-a-digest".into(),
        "invalid chunk"
    );
    rejects_manifest_mutation!(
        rejects_duplicate_object_id,
        |s: &mut Session| s.nodes.push(s.nodes[0].clone()),
        "duplicate global object ID"
    );
    rejects_manifest_mutation!(
        rejects_broken_graph_reference,
        |s: &mut Session| s.nodes[1].inputs[0] = NodeId::new("missing").unwrap(),
        "missing input"
    );
    rejects_manifest_mutation!(
        rejects_missing_branch_head,
        |s: &mut Session| {
            s.workspace_revisions[0].branches[0].head_project_revision_id =
                ProjectRevisionId::new("missing").unwrap()
        },
        "missing head"
    );
    rejects_manifest_mutation!(
        rejects_missing_active_branch,
        |s: &mut Session| {
            s.workspace_revisions[0].active_branch_id = Some(BranchId::new("missing").unwrap())
        },
        "invalid active branch"
    );
    rejects_manifest_mutation!(
        rejects_comparison_output_mismatch,
        |s: &mut Session| {
            s.workspace_revisions[0].comparison_slots.a = Some(ComparisonSlot {
                project_revision_id: s.project_revisions[0].id.clone(),
                layer_revision_id: s.layer_revisions[0].id.clone(),
                output_node_id: s.nodes[0].id.clone(),
                extensions: Extensions::new(),
            })
        },
        "comparison slot does not match"
    );
    rejects_manifest_mutation!(
        rejects_missing_comparison_project,
        |s: &mut Session| {
            s.workspace_revisions[0].comparison_slots.a = Some(ComparisonSlot {
                project_revision_id: ProjectRevisionId::new("missing").unwrap(),
                layer_revision_id: s.layer_revisions[0].id.clone(),
                output_node_id: s.layer_revisions[0].output_node_id.clone(),
                extensions: Extensions::new(),
            })
        },
        "comparison slot has missing project"
    );

    macro_rules! rejects_missing_field {
        ($name:ident, $object:literal, $field:literal) => {
            #[test]
            fn $name() {
                let (session, _) = example();
                let mut value = serde_json::to_value(session).unwrap();
                value
                    .pointer_mut($object)
                    .unwrap()
                    .as_object_mut()
                    .unwrap()
                    .remove($field);
                assert!(
                    parse_unique_json::<Session>(&serde_json::to_vec(&value).unwrap()).is_err()
                );
            }
        };
    }

    rejects_missing_field!(requires_source_location, "/sources/0", "location");
    rejects_missing_field!(requires_source_digest, "/sources/0", "sha256");
    rejects_missing_field!(requires_analysis_backend, "/analyses/0", "backend");
    rejects_missing_field!(requires_analysis_parameters, "/analyses/0", "parameters");
    rejects_missing_field!(requires_chunk_digest, "/analyses/0/chunks/0", "sha256");
    rejects_missing_field!(
        requires_chunk_frame_count,
        "/analyses/0/chunks/0",
        "frame_count"
    );
    rejects_missing_field!(requires_node_input_list, "/nodes/1", "inputs");
    rejects_missing_field!(requires_freeze_resolution, "/nodes/1/params", "resolution");
    rejects_missing_field!(requires_selection_definition, "/selections/0", "definition");
    rejects_missing_field!(
        requires_layer_baseline,
        "/layer_revisions/0",
        "baseline_node_id"
    );
    rejects_missing_field!(
        requires_project_layers,
        "/project_revisions/0",
        "layer_revision_ids"
    );
    rejects_missing_field!(
        requires_workspace_branches,
        "/workspace_revisions/0",
        "branches"
    );
    rejects_missing_field!(
        requires_branch_head,
        "/workspace_revisions/0/branches/0",
        "head_project_revision_id"
    );
    rejects_missing_field!(
        requires_comparison_output,
        "/workspace_revisions/0/comparison_slots/A",
        "output_node_id"
    );
    rejects_missing_field!(requires_history_redo, "/history", "redo");

    #[test]
    fn undeclared_core_field_is_not_silently_discarded() {
        let (session, _) = example();
        let mut value = serde_json::to_value(session).unwrap();
        value["nodes"][0]["unexpected"] = serde_json::json!(true);
        assert!(parse_unique_json::<Session>(&serde_json::to_vec(&value).unwrap()).is_err());
    }

    #[test]
    fn missing_required_archive_chunk_names_the_asset() {
        let (session, _) = example();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing.spivac");
        let mut writer = ZipWriter::new(File::create(&path).unwrap());
        writer
            .start_file("manifest.json", SimpleFileOptions::default())
            .unwrap();
        serde_json::to_writer(&mut writer, &session).unwrap();
        writer.finish().unwrap();
        let error = match LoadedSession::open(path) {
            Ok(_) => panic!("missing chunk was accepted"),
            Err(error) => error,
        };
        assert!(
            error.to_string().contains("analyses/an1/chunk-0.jsonl"),
            "{error}"
        );
    }

    #[test]
    fn save_rejects_asset_larger_than_declared_without_replacing_target() {
        let (session, mut assets) = example();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("session.spivac");
        save(&path, &session, &assets).unwrap();
        let before = std::fs::read(&path).unwrap();
        assets
            .get_mut("analyses/an1/chunk-0.jsonl")
            .unwrap()
            .push(b'X');
        let error = save(&path, &session, &assets).unwrap_err();
        assert!(
            error.to_string().contains("exceeds declared size"),
            "{error}"
        );
        assert_eq!(std::fs::read(path).unwrap(), before);
    }

    #[test]
    fn rejects_missing_required_nullable_observation_fields() {
        let (_, assets) = example();
        let frame: Value = parse_unique_json(&assets["analyses/an1/chunk-0.jsonl"]).unwrap();
        for field in ["phase_radians", "track_id"] {
            let mut mutated = frame.clone();
            mutated["observations"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(
                parse_unique_json::<AnalysisFrame>(&serde_json::to_vec(&mutated).unwrap()).is_err(),
                "{field}"
            );
        }
    }

    #[test]
    fn corrupted_chunk_digest_is_reported_on_read() {
        let (session, mut assets) = example();
        assets.get_mut("analyses/an1/chunk-0.jsonl").unwrap()[0] = b'X';
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("corrupt.spivac");
        let mut writer = ZipWriter::new(File::create(&path).unwrap());
        let options = SimpleFileOptions::default();
        writer.start_file("manifest.json", options).unwrap();
        serde_json::to_writer(&mut writer, &session).unwrap();
        for (name, data) in assets {
            writer.start_file(name, options).unwrap();
            writer.write_all(&data).unwrap();
        }
        writer.finish().unwrap();
        let loaded = LoadedSession::open(path).unwrap();
        let error = loaded
            .analysis_store(&session.analyses[0].id)
            .unwrap()
            .frame(0)
            .expect_err("invalid checksum");
        assert!(error.to_string().contains("SHA-256"), "{error}");
    }

    #[test]
    fn truncated_archive_is_rejected() {
        let (session, assets) = example();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("truncated.spivac");
        save(&path, &session, &assets).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.truncate(bytes.len() / 2);
        std::fs::write(&path, bytes).unwrap();
        assert!(LoadedSession::open(path).is_err());
    }
}
