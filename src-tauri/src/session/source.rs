use super::{Extensions, LoadedSession, SourceId, SourceLocation};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SourceAccessError {
    #[error("source {0} does not exist")]
    MissingSource(SourceId),
    #[error("source location is not a linked file")]
    NotLinked,
    #[error("invalid or unsupported file URI: {0}")]
    InvalidUri(String),
    #[error("percent-encoded path separators are unsupported: {0}")]
    EncodedSeparator(String),
    #[error("file URI cannot be resolved on this platform: {0}")]
    UnsupportedPlatform(String),
    #[error("relink would overwrite an existing location extension: {0}")]
    ExtensionConflict(String),
    #[error("cannot resolve session path: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug)]
pub enum LinkedSourceStatus {
    Available {
        path: PathBuf,
    },
    Missing {
        path: PathBuf,
    },
    Changed {
        path: PathBuf,
        actual_sha256: String,
    },
    Inaccessible {
        path: PathBuf,
        error: io::Error,
    },
}

impl LinkedSourceStatus {
    pub fn relink_required(&self) -> bool {
        !matches!(self, Self::Available { .. })
    }
}

#[derive(Debug)]
pub enum RelinkResult {
    Relinked { path: PathBuf },
    Rejected(LinkedSourceStatus),
}

fn decode_path(value: &str) -> Result<String, SourceAccessError> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' {
            let pair = bytes.get(index + 1..index + 3);
            let hex = |b: u8| (b as char).to_digit(16).map(|n| n as u8);
            let decoded_byte = pair
                .and_then(|pair| Some((hex(pair[0])? << 4) | hex(pair[1])?))
                .ok_or_else(|| SourceAccessError::InvalidUri(value.into()))?;
            if decoded_byte == b'/' || decoded_byte == b'\\' {
                return Err(SourceAccessError::EncodedSeparator(value.into()));
            }
            decoded.push(decoded_byte);
            index += 3;
        } else {
            if !byte.is_ascii_alphanumeric() && !b"-._~!$&'()*+,;=:@/".contains(&byte) {
                return Err(SourceAccessError::InvalidUri(value.into()));
            }
            decoded.push(byte);
            index += 1;
        }
    }
    let decoded =
        String::from_utf8(decoded).map_err(|_| SourceAccessError::InvalidUri(value.into()))?;
    if decoded.chars().any(char::is_control) {
        return Err(SourceAccessError::InvalidUri(value.into()));
    }
    Ok(decoded)
}

pub(super) fn validate_relative_uri(uri: &str) -> Result<String, SourceAccessError> {
    let decoded = decode_path(uri)?;
    if decoded.is_empty()
        || decoded.starts_with('/')
        || uri
            .split('/')
            .next()
            .is_some_and(|segment| segment.contains(':'))
    {
        return Err(SourceAccessError::InvalidUri(uri.into()));
    }
    Ok(decoded)
}

pub(super) fn validate_absolute_uri(uri: &str) -> Result<String, SourceAccessError> {
    let rest = uri
        .get(7..)
        .filter(|_| {
            uri.get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file://"))
        })
        .ok_or_else(|| SourceAccessError::InvalidUri(uri.into()))?;
    let path = if rest.starts_with('/') {
        rest
    } else {
        let (authority, _) = rest
            .split_once('/')
            .ok_or_else(|| SourceAccessError::InvalidUri(uri.into()))?;
        if !authority.eq_ignore_ascii_case("localhost") {
            return Err(SourceAccessError::InvalidUri(uri.into()));
        }
        &rest[authority.len()..]
    };
    let decoded = decode_path(path)?;
    if !decoded.starts_with('/') || decoded.starts_with("//") {
        return Err(SourceAccessError::InvalidUri(uri.into()));
    }
    Ok(decoded)
}

fn append_uri_segments(mut base: PathBuf, path: &str) -> PathBuf {
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                base.pop();
            }
            _ => base.push(segment),
        }
    }
    base
}

fn linked_path(
    session_path: &Path,
    location: &SourceLocation,
) -> Result<PathBuf, SourceAccessError> {
    match location {
        SourceLocation::Relative { uri, .. } => {
            let relative = validate_relative_uri(uri)?;
            let parent = session_path.parent().unwrap_or_else(|| Path::new(""));
            let base = if parent.is_absolute() {
                parent.to_path_buf()
            } else {
                std::env::current_dir()?.join(parent)
            };
            #[cfg(windows)]
            if relative.contains([':', '\\']) {
                return Err(SourceAccessError::UnsupportedPlatform(uri.clone()));
            }
            Ok(append_uri_segments(base, &relative))
        }
        SourceLocation::AbsoluteFile { uri, .. } => {
            let decoded = validate_absolute_uri(uri)?;
            #[cfg(windows)]
            {
                let is_drive = decoded.as_bytes().get(2) == Some(&b':');
                if !is_drive
                    || decoded.as_bytes().get(3) != Some(&b'/')
                    || !decoded
                        .as_bytes()
                        .get(1)
                        .is_some_and(u8::is_ascii_alphabetic)
                    || decoded[3..].contains([':', '\\'])
                {
                    return Err(SourceAccessError::UnsupportedPlatform(uri.clone()));
                }
                Ok(append_uri_segments(
                    PathBuf::from(format!("{}\\", &decoded[1..3])),
                    &decoded[4..],
                ))
            }
            #[cfg(not(windows))]
            {
                Ok(append_uri_segments(PathBuf::from("/"), &decoded))
            }
        }
        SourceLocation::Embedded { .. } => Err(SourceAccessError::NotLinked),
    }
}

fn inspect(path: PathBuf, expected: &str) -> LinkedSourceStatus {
    let hash_file = || -> io::Result<String> {
        if !std::fs::metadata(&path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source is not a regular file",
            ));
        }
        let mut file = File::open(&path)?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source is not a regular file",
            ));
        }
        let mut hash = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
        }
        Ok(format!("{:x}", hash.finalize()))
    };
    match hash_file() {
        Ok(hash) if hash == expected => LinkedSourceStatus::Available { path },
        Ok(actual_sha256) => LinkedSourceStatus::Changed {
            path,
            actual_sha256,
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            LinkedSourceStatus::Missing { path }
        }
        Err(error) => LinkedSourceStatus::Inaccessible { path, error },
    }
}

fn location_extensions(location: &SourceLocation) -> &Extensions {
    match location {
        SourceLocation::Embedded { extensions, .. }
        | SourceLocation::Relative { extensions, .. }
        | SourceLocation::AbsoluteFile { extensions, .. } => extensions,
    }
}

fn location_extensions_mut(location: &mut SourceLocation) -> &mut Extensions {
    match location {
        SourceLocation::Embedded { extensions, .. }
        | SourceLocation::Relative { extensions, .. }
        | SourceLocation::AbsoluteFile { extensions, .. } => extensions,
    }
}

impl LoadedSession {
    /// Resolve a candidate location without opening it. The caller must
    /// disclose and authorize external access before inspecting or using it.
    pub fn linked_location_path(
        &self,
        location: &SourceLocation,
    ) -> Result<PathBuf, SourceAccessError> {
        linked_path(&self.path, location)
    }

    /// Resolve a linked path without opening the source. Callers must disclose it
    /// and obtain authorization before inspecting or opening the file.
    pub fn linked_source_path(&self, id: &SourceId) -> Result<PathBuf, SourceAccessError> {
        let source = self
            .session
            .sources
            .iter()
            .find(|source| &source.id == id)
            .ok_or_else(|| SourceAccessError::MissingSource(id.clone()))?;
        linked_path(&self.path, &source.location)
    }

    /// Caller must authorize the resolved path, including symlink targets,
    /// before calling. The digest verifies bytes read during this call only.
    pub fn inspect_linked_source_authorized(
        &self,
        id: &SourceId,
    ) -> Result<LinkedSourceStatus, SourceAccessError> {
        let source = self
            .session
            .sources
            .iter()
            .find(|source| &source.id == id)
            .ok_or_else(|| SourceAccessError::MissingSource(id.clone()))?;
        Ok(inspect(
            linked_path(&self.path, &source.location)?,
            &source.sha256,
        ))
    }

    /// Caller must authorize the candidate path, including symlink targets.
    /// Only a digest-matching location is persisted; later file replacement
    /// is not prevented or detected by this result.
    pub fn relink_source_authorized(
        &mut self,
        id: &SourceId,
        mut location: SourceLocation,
    ) -> Result<RelinkResult, SourceAccessError> {
        let path = linked_path(&self.path, &location)?;
        let source = self
            .session
            .sources
            .iter_mut()
            .find(|source| &source.id == id)
            .ok_or_else(|| SourceAccessError::MissingSource(id.clone()))?;
        let old_extensions = location_extensions(&source.location);
        let new_extensions = location_extensions_mut(&mut location);
        for (key, value) in old_extensions.iter() {
            if new_extensions
                .get(key)
                .is_some_and(|existing| existing != value)
            {
                return Err(SourceAccessError::ExtensionConflict(key.clone()));
            }
            new_extensions
                .entry(key.clone())
                .or_insert_with(|| value.clone());
        }
        match inspect(path, &source.sha256) {
            LinkedSourceStatus::Available { path } => {
                source.location = location;
                Ok(RelinkResult::Relinked { path })
            }
            status => Ok(RelinkResult::Rejected(status)),
        }
    }
}
