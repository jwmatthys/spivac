use crate::domain::{valid_integer, Analysis, AnalysisFrame, Observation, ObservationId, TrackId};
use crate::session::{parse_unique_json, MAX_ANALYSIS_CHUNK_BYTES};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::Arc;
use thiserror::Error;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub enum AnalysisError {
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
    #[error("analysis archive changed during access")]
    ArchiveChanged,
}

pub struct AnalysisStore {
    analysis: Arc<Analysis>,
    archive_path: PathBuf,
    loaded: HashMap<usize, Arc<[AnalysisFrame]>>,
    loaded_identity: Option<Vec<u8>>,
}

impl AnalysisStore {
    pub fn new(analysis: Arc<Analysis>, archive_path: impl Into<PathBuf>) -> Self {
        Self {
            analysis,
            archive_path: archive_path.into(),
            loaded: HashMap::new(),
            loaded_identity: None,
        }
    }

    pub fn metadata(&self) -> &Analysis {
        &self.analysis
    }

    pub(crate) fn cache_identity(&self) -> Result<Vec<u8>, AnalysisError> {
        let path = self.archive_path.canonicalize()?;
        let mut file = File::open(&path)?;
        let metadata = file.metadata()?;
        let mut digest = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            digest.update(&buffer[..count]);
        }
        let modified = metadata.modified()?;
        let mut identity = path.as_os_str().as_encoded_bytes().to_vec();
        identity.extend_from_slice(&metadata.len().to_le_bytes());
        match modified.duration_since(std::time::UNIX_EPOCH) {
            Ok(duration) => {
                identity.push(0);
                identity.extend_from_slice(&duration.as_secs().to_le_bytes());
                identity.extend_from_slice(&duration.subsec_nanos().to_le_bytes());
            }
            Err(error) => {
                let duration = error.duration();
                identity.push(1);
                identity.extend_from_slice(&duration.as_secs().to_le_bytes());
                identity.extend_from_slice(&duration.subsec_nanos().to_le_bytes());
            }
        }
        identity.extend_from_slice(&digest.finalize());
        Ok(identity)
    }

    pub fn clear_cache(&mut self) {
        self.loaded.clear();
        self.loaded_identity = None;
    }

    pub fn chunk(&mut self, index: usize) -> Result<Arc<[AnalysisFrame]>, AnalysisError> {
        let identity = self.cache_identity()?;
        let frames = self.chunk_with_identity(index, &identity)?;
        if self.cache_identity()? != identity {
            self.clear_cache();
            return Err(AnalysisError::ArchiveChanged);
        }
        Ok(frames)
    }

    fn chunk_with_identity(
        &mut self,
        index: usize,
        identity: &[u8],
    ) -> Result<Arc<[AnalysisFrame]>, AnalysisError> {
        if self.loaded_identity.as_deref() != Some(identity) {
            self.loaded.clear();
            self.loaded_identity = Some(identity.to_vec());
        }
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
        let mut archive = ZipArchive::new(File::open(&self.archive_path)?)?;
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

    pub fn verify_all(&mut self) -> Result<(), AnalysisError> {
        let identity = self.cache_identity()?;
        let mut observations = BTreeSet::new();
        let mut previous_time = None;
        for index in 0..self.analysis.chunks.len() {
            let path = self.analysis.chunks[index].path.clone();
            for frame in self.chunk_with_identity(index, &identity)?.iter() {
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
        if self.cache_identity()? != identity {
            self.clear_cache();
            return Err(AnalysisError::ArchiveChanged);
        }
        Ok(())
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
