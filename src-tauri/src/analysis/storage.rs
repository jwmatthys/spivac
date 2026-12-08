use crate::domain::{
    valid_integer, Analysis, AnalysisFrame, ElementRef, NodeId, Observation, ObservationId,
    Selection, SelectionDefinition, SelectionDomain, SelectionId, TrackId,
};
use crate::session::{parse_unique_json, MAX_ANALYSIS_CHUNK_BYTES};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use thiserror::Error;
use zip::ZipArchive;

pub const MAX_ARCHIVE_SNAPSHOT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("cannot read session archive snapshot: {0}")]
    Io(#[from] std::io::Error),
    #[error(
        "session archive is {size} bytes, exceeding the {limit}-byte in-memory snapshot limit"
    )]
    TooLarge { size: u64, limit: u64 },
    #[error("cannot allocate {size}-byte session archive snapshot: {reason}")]
    Allocation { size: u64, reason: String },
}

pub(crate) fn read_archive_snapshot(path: &Path) -> Result<Arc<Vec<u8>>, SnapshotError> {
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    Ok(Arc::new(read_bounded_snapshot(
        file,
        size,
        MAX_ARCHIVE_SNAPSHOT_BYTES,
    )?))
}

fn read_bounded_snapshot<R: Read>(
    reader: R,
    size: u64,
    limit: u64,
) -> Result<Vec<u8>, SnapshotError> {
    if size > limit {
        return Err(SnapshotError::TooLarge { size, limit });
    }
    let capacity = usize::try_from(size).map_err(|_| SnapshotError::TooLarge { size, limit })?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|error| SnapshotError::Allocation {
            size,
            reason: error.to_string(),
        })?;
    let read_limit = limit
        .checked_add(1)
        .ok_or(SnapshotError::TooLarge { size: limit, limit })?;
    reader.take(read_limit).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(SnapshotError::TooLarge {
            size: bytes.len() as u64,
            limit,
        });
    }
    Ok(bytes)
}

#[derive(Debug, Error)]
pub enum AnalysisError {
    #[error("{0}")]
    Snapshot(#[from] SnapshotError),
    #[error("analysis I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("analysis archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("invalid analysis chunk {path}: {reason}")]
    InvalidChunk { path: String, reason: String },
    #[error("frame {0} not found")]
    FrameNotFound(u64),
    #[error("track {0} not found")]
    TrackNotFound(TrackId),
    #[error("observation {0} not found")]
    ObservationNotFound(ObservationId),
}

pub struct AnalysisStore {
    analysis: Arc<Analysis>,
    archive: Arc<Vec<u8>>,
    fingerprint: OnceLock<[u8; 32]>,
    loaded: HashMap<usize, Arc<[AnalysisFrame]>>,
}

impl AnalysisStore {
    /// Capture an archive snapshot; disk changes require a new snapshot.
    pub fn new(
        analysis: Arc<Analysis>,
        archive_path: impl Into<PathBuf>,
    ) -> Result<Self, AnalysisError> {
        let archive = read_archive_snapshot(&archive_path.into())?;
        Ok(Self::from_snapshot(analysis, archive))
    }

    pub(crate) fn from_snapshot(analysis: Arc<Analysis>, archive: Arc<Vec<u8>>) -> Self {
        Self {
            analysis,
            archive,
            fingerprint: OnceLock::new(),
            loaded: HashMap::new(),
        }
    }

    pub fn metadata(&self) -> &Analysis {
        &self.analysis
    }

    pub(crate) fn cache_identity(&self) -> &[u8; 32] {
        self.fingerprint
            .get_or_init(|| Sha256::digest(self.archive.as_slice()).into())
    }

    pub fn clear_cache(&mut self) {
        self.loaded.clear();
    }

    pub fn chunk(&mut self, index: usize) -> Result<Arc<[AnalysisFrame]>, AnalysisError> {
        if let Some(frames) = self.loaded.get(&index) {
            return Ok(Arc::clone(frames));
        }
        let descriptor =
            self.analysis
                .chunks
                .get(index)
                .ok_or_else(|| AnalysisError::InvalidChunk {
                    path: format!("chunk index {index}"),
                    reason: "chunk does not exist".into(),
                })?;
        let mut archive = ZipArchive::new(Cursor::new(self.archive.as_slice()))?;
        let bytes = read_verified_entry(
            &mut archive,
            &descriptor.path,
            descriptor.byte_length,
            &descriptor.sha256,
        )?;
        if bytes.last() != Some(&b'\n') || bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            return Err(invalid(
                &descriptor.path,
                "JSONL must be UTF-8 without BOM and end in LF",
            ));
        }
        let mut frames = Vec::new();
        let mut observation_ids = BTreeSet::new();
        let mut previous_time = None;
        for line in bytes[..bytes.len() - 1].split(|byte| *byte == b'\n') {
            if line.is_empty() {
                return Err(invalid(&descriptor.path, "empty JSONL line"));
            }
            let frame: AnalysisFrame = parse_unique_json(line)
                .map_err(|error| invalid(&descriptor.path, &format!("invalid frame: {error}")))?;
            let expected = descriptor
                .first_frame
                .checked_add(frames.len() as u64)
                .ok_or_else(|| invalid(&descriptor.path, "frame index overflow"))?;
            if frame.frame_index != expected
                || !valid_integer(frame.sample_index)
                || !frame.timestamp_seconds.is_finite()
                || frame.timestamp_seconds < 0.0
                || previous_time.is_some_and(|time| frame.timestamp_seconds < time)
            {
                return Err(invalid(
                    &descriptor.path,
                    "invalid frame index or timestamp",
                ));
            }
            let mut tracks = BTreeSet::new();
            for observation in &frame.observations {
                if !observation.frequency_hz.is_finite()
                    || observation.frequency_hz <= 0.0
                    || !observation.amplitude.is_finite()
                    || observation.amplitude < 0.0
                    || observation.phase_radians.is_some_and(|p| !p.is_finite())
                    || !observation_ids.insert(observation.id.clone())
                {
                    return Err(invalid(
                        &descriptor.path,
                        "invalid or duplicate observation",
                    ));
                }
                if let Some(track) = &observation.track_id {
                    if !self.analysis.track_ids.contains(track) || !tracks.insert(track.clone()) {
                        return Err(invalid(
                            &descriptor.path,
                            "unknown or duplicate frame track",
                        ));
                    }
                }
            }
            previous_time = Some(frame.timestamp_seconds);
            frames.push(frame);
        }
        if frames.len() as u64 != descriptor.frame_count {
            return Err(invalid(&descriptor.path, "frame count mismatch"));
        }
        let frames: Arc<[AnalysisFrame]> = frames.into();
        self.loaded.insert(index, Arc::clone(&frames));
        Ok(frames)
    }

    pub fn frame(&mut self, index: u64) -> Result<AnalysisFrame, AnalysisError> {
        let chunk = self
            .analysis
            .chunks
            .iter()
            .position(|chunk| {
                index >= chunk.first_frame && index - chunk.first_frame < chunk.frame_count
            })
            .ok_or(AnalysisError::FrameNotFound(index))?;
        let first = self.analysis.chunks[chunk].first_frame;
        let offset =
            usize::try_from(index - first).map_err(|_| AnalysisError::FrameNotFound(index))?;
        self.chunk(chunk)?
            .get(offset)
            .cloned()
            .ok_or(AnalysisError::FrameNotFound(index))
    }

    pub fn observation(&mut self, id: &ObservationId) -> Result<Observation, AnalysisError> {
        for index in 0..self.analysis.chunks.len() {
            for frame in self.chunk(index)?.iter() {
                if let Some(observation) = frame
                    .observations
                    .iter()
                    .find(|observation| &observation.id == id)
                {
                    return Ok(observation.clone());
                }
            }
            self.loaded.remove(&index);
        }
        Err(AnalysisError::ObservationNotFound(id.clone()))
    }

    pub fn track(&mut self, id: &TrackId) -> Result<Vec<(u64, Observation)>, AnalysisError> {
        if !self.analysis.track_ids.contains(id) {
            return Err(AnalysisError::TrackNotFound(id.clone()));
        }
        let mut result = Vec::new();
        for index in 0..self.analysis.chunks.len() {
            for frame in self.chunk(index)?.iter() {
                for observation in &frame.observations {
                    if observation.track_id.as_ref() == Some(id) {
                        result.push((frame.frame_index, observation.clone()));
                    }
                }
            }
            self.loaded.remove(&index);
        }
        Ok(result)
    }

    /// Create a captured track selector for use by a graph filter operation.
    pub fn select_track(
        &self,
        selection_id: SelectionId,
        name: impl Into<String>,
        anchor_node_id: NodeId,
        track_id: &TrackId,
    ) -> Result<Selection, AnalysisError> {
        self.select_tracks(
            selection_id,
            name,
            anchor_node_id,
            std::slice::from_ref(track_id),
        )
    }

    /// Create a captured selector for the union of the supplied tracks.
    ///
    /// Duplicate track IDs are collapsed, and the resulting members are sorted
    /// deterministically. An empty list creates a valid empty selection.
    pub fn select_tracks(
        &self,
        selection_id: SelectionId,
        name: impl Into<String>,
        anchor_node_id: NodeId,
        track_ids: &[TrackId],
    ) -> Result<Selection, AnalysisError> {
        let track_ids: BTreeSet<_> = track_ids.iter().cloned().collect();
        if let Some(track_id) = track_ids
            .iter()
            .find(|track_id| !self.analysis.track_ids.contains(track_id))
        {
            return Err(AnalysisError::TrackNotFound(track_id.clone()));
        }

        Ok(captured_selection(
            selection_id,
            name,
            anchor_node_id,
            SelectionDomain::Tracks,
            track_ids
                .into_iter()
                .map(|track_id| ElementRef::Track {
                    analysis_id: self.analysis.id.clone(),
                    track_id,
                    extensions: BTreeMap::new(),
                })
                .collect(),
        ))
    }

    /// Freeze a track as exact observation references, independent of later
    /// changes to that track's membership.
    pub fn freeze_track(
        &mut self,
        selection_id: SelectionId,
        name: impl Into<String>,
        anchor_node_id: NodeId,
        track_id: &TrackId,
    ) -> Result<Selection, AnalysisError> {
        let analysis_id = self.analysis.id.clone();
        let observations = self.track(track_id)?;
        Ok(captured_selection(
            selection_id,
            name,
            anchor_node_id,
            SelectionDomain::Observations,
            observations
                .into_iter()
                .map(|(_, observation)| ElementRef::Observation {
                    analysis_id: analysis_id.clone(),
                    observation_id: observation.id,
                    extensions: BTreeMap::new(),
                })
                .collect(),
        ))
    }

    pub fn verify_all(&mut self) -> Result<(), AnalysisError> {
        let mut observations = BTreeSet::new();
        let mut previous_time = None;
        for index in 0..self.analysis.chunks.len() {
            let path = self.analysis.chunks[index].path.clone();
            for frame in self.chunk(index)?.iter() {
                if previous_time.is_some_and(|time| frame.timestamp_seconds < time) {
                    return Err(invalid(&path, "timestamps decrease across chunks"));
                }
                previous_time = Some(frame.timestamp_seconds);
                for observation in &frame.observations {
                    if !observations.insert(observation.id.clone()) {
                        return Err(invalid(&path, "duplicate observation across chunks"));
                    }
                }
            }
            self.loaded.remove(&index);
        }
        Ok(())
    }
}

fn captured_selection(
    id: SelectionId,
    name: impl Into<String>,
    anchor_node_id: NodeId,
    domain: SelectionDomain,
    members: Vec<ElementRef>,
) -> Selection {
    Selection {
        id,
        name: name.into(),
        anchor_node_id,
        domain,
        definition: SelectionDefinition::Captured {
            members,
            extensions: BTreeMap::new(),
        },
        extensions: BTreeMap::new(),
    }
}

pub(crate) fn read_verified_entry<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    path: &str,
    byte_length: u64,
    expected_hash: &str,
) -> Result<Vec<u8>, AnalysisError> {
    if byte_length > MAX_ANALYSIS_CHUNK_BYTES {
        return Err(invalid(path, "chunk exceeds 64 MiB limit"));
    }
    let file = archive.by_name(path).map_err(|error| match error {
        zip::result::ZipError::FileNotFound => invalid(path, "required chunk is missing"),
        other => AnalysisError::Archive(other),
    })?;
    if file.size() != byte_length {
        return Err(invalid(path, "declared byte length does not match archive"));
    }
    let limit = byte_length
        .checked_add(1)
        .ok_or_else(|| invalid(path, "byte length overflow"))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != byte_length || format!("{:x}", Sha256::digest(&bytes)) != expected_hash
    {
        return Err(invalid(path, "byte length or SHA-256 mismatch"));
    }
    Ok(bytes)
}

fn invalid(path: &str, reason: &str) -> AnalysisError {
    AnalysisError::InvalidChunk {
        path: path.into(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_fingerprint_is_retained_when_chunk_cache_is_cleared() {
        let (session, _) = crate::session::tests::example();
        let mut store = AnalysisStore::from_snapshot(
            Arc::new(session.analyses[0].clone()),
            Arc::new(b"archive snapshot".to_vec()),
        );
        assert!(store.fingerprint.get().is_none());
        let first = store.cache_identity() as *const [u8; 32];
        assert_eq!(
            store.cache_identity().as_slice(),
            Sha256::digest(b"archive snapshot").as_slice()
        );
        store.clear_cache();
        assert_eq!(first, store.cache_identity() as *const [u8; 32]);
    }

    #[test]
    fn snapshot_size_limit_accepts_exact_boundary_and_rejects_one_byte_over() {
        assert_eq!(
            read_bounded_snapshot(Cursor::new(b"12345678"), 8, 8).unwrap(),
            b"12345678"
        );
        assert!(matches!(
            read_bounded_snapshot(Cursor::new(b"123456789"), 9, 8),
            Err(SnapshotError::TooLarge { size: 9, limit: 8 })
        ));
    }

    #[test]
    fn snapshot_size_limit_detects_growth_after_metadata_read() {
        assert!(matches!(
            read_bounded_snapshot(Cursor::new(b"123456789"), 7, 8),
            Err(SnapshotError::TooLarge { size: 9, limit: 8 })
        ));
    }
}
