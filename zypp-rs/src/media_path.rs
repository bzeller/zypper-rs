use std::fmt;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

/// A validated path relative to a medium root.
///
/// Construction rejects absolute paths, `..` traversal, empty paths, and NUL
/// bytes. Backends can therefore join this path to a trusted root without
/// re-validating for path traversal.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct MediaPath(PathBuf);

#[derive(Debug, Error, Eq, PartialEq)]
pub enum MediaPathError {
    #[error("media path is empty")]
    Empty,

    #[error("media path contains a NUL byte")]
    Nul,

    #[error("media path must be relative")]
    Absolute,

    #[error("media path must not contain `..`")]
    ParentTraversal,
}

impl MediaPath {
    pub fn parse(value: &str) -> Result<Self, MediaPathError> {
        if value.is_empty() {
            return Err(MediaPathError::Empty);
        }

        if value.contains('\0') {
            return Err(MediaPathError::Nul);
        }

        let path = Path::new(value);
        if path.is_absolute() {
            return Err(MediaPathError::Absolute);
        }

        let mut normalized = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => normalized.push(part),
                Component::CurDir => {}
                Component::ParentDir => return Err(MediaPathError::ParentTraversal),
                Component::RootDir | Component::Prefix(_) => {
                    return Err(MediaPathError::Absolute);
                }
            }
        }

        if normalized.as_os_str().is_empty() {
            return Err(MediaPathError::Empty);
        }

        Ok(Self(normalized))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    pub fn into_path_buf(self) -> PathBuf {
        self.0
    }
}

impl AsRef<Path> for MediaPath {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl fmt::Display for MediaPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_relative_file_paths() {
        let path = MediaPath::parse("repodata/repomd.xml").expect("valid media path");
        assert_eq!(path.as_path(), Path::new("repodata/repomd.xml"));
        assert_eq!(path.to_string(), "repodata/repomd.xml");
    }

    #[test]
    fn accepts_single_component() {
        let path = MediaPath::parse("repomd.xml").expect("valid media path");
        assert_eq!(path.as_path(), Path::new("repomd.xml"));
    }

    #[test]
    fn normalizes_cur_dir_components() {
        let path = MediaPath::parse("repodata/./repomd.xml").expect("valid media path");
        assert_eq!(path.as_path(), Path::new("repodata/repomd.xml"));
    }

    #[test]
    fn rejects_empty_path() {
        assert_eq!(MediaPath::parse(""), Err(MediaPathError::Empty));
    }

    #[test]
    fn rejects_absolute_path() {
        assert_eq!(
            MediaPath::parse("/etc/passwd"),
            Err(MediaPathError::Absolute)
        );
    }

    #[test]
    fn rejects_parent_traversal() {
        assert_eq!(
            MediaPath::parse("../outside"),
            Err(MediaPathError::ParentTraversal)
        );
        assert_eq!(
            MediaPath::parse("repodata/../../outside"),
            Err(MediaPathError::ParentTraversal)
        );
    }

    #[test]
    fn rejects_cur_dir_only() {
        assert_eq!(MediaPath::parse("."), Err(MediaPathError::Empty));
    }

    #[test]
    fn rejects_nul_byte() {
        assert_eq!(MediaPath::parse("repo\0data"), Err(MediaPathError::Nul));
    }
}
