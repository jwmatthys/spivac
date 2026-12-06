use crate::domain::*;
use crate::graph::{nonnegative, positive, GraphError, TransformationGraph};
use serde::de::{DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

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
        let all_ids = std::iter::once(self.session.id.as_str())
            .chain(self.sources.iter().map(|x| x.id.as_str()))
            .chain(self.analyses.iter().map(|x| x.id.as_str()))
            .chain(self.nodes.iter().map(|x| x.id.as_str()))
            .chain(self.selections.iter().map(|x| x.id.as_str()))
            .chain(self.layer_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.project_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.workspace_revisions.iter().map(|x| x.id.as_str()))
            .chain(self.commands.iter().map(|x| x.id.as_str()));
        unique(all_ids, "global object ID")?;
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
                    if uri.is_empty() || uri.starts_with('/') || uri.contains(['\\', '\0', ':']) {
                        return Err(invalid(format!(
                            "invalid relative source URI for {}",
                            source.id
                        )));
                    }
                }
                SourceLocation::AbsoluteFile { uri, .. } => {
                    if !uri.starts_with("file:///") || uri.contains(['\\', '\0']) {
                        return Err(invalid(format!("invalid file URI for {}", source.id)));
                    }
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
                    || !valid_sha256(&chunk.sha256)
                    || !valid_entry_path(&chunk.path)
                    || !chunk
                        .path
                        .starts_with(&format!("analyses/{}/", analysis.id))
                    || !asset_paths.insert(chunk.path.clone())
                {
                    return Err(invalid(format!("invalid chunk {}", chunk.path)));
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
}

impl LoadedSession {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        let path = path.as_ref();
        let mut archive = ZipArchive::new(File::open(path)?)?;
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
            let file = archive.by_name(asset)?;
            if file.size() != length {
                return Err(invalid(format!("asset {asset} has wrong size")));
            }
        }
        Ok(Self {
            session,
            path: path.to_path_buf(),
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
        Ok(crate::analysis::AnalysisStore::new(
            Arc::new(analysis.clone()),
            &self.path,
        ))
    }

    pub fn assets(&self) -> ArchiveAssets {
        ArchiveAssets {
            path: self.path.clone(),
        }
    }
}

pub trait AssetSource {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError>;
}

pub struct ArchiveAssets {
    path: PathBuf,
}

impl AssetSource for ArchiveAssets {
    fn copy_asset(&self, name: &str, output: &mut dyn Write) -> Result<(), SessionError> {
        let mut archive = ZipArchive::new(File::open(&self.path)?)?;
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
        for (name, _, _) in required_assets(session) {
            writer.start_file(name, options)?;
            assets.copy_asset(name, &mut writer)?;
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
}
