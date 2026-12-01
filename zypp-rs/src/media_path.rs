use std::fmt;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

/// A path exactly as it appears in repository metadata.
///
/// RPM-MD locations are relative to the repository metadata directory and may
/// legitimately contain `..`, e.g. `../../packages/foo.rpm` for a shared
/// package tree above an architecture-specific repository.
///
/// This type is deliberately *not* safe to join directly. Resolve it against a
/// validated base with [`MediaPath::resolve`].
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct RepoPath(PathBuf);

/// A validated path relative to a medium root.
///
/// Resolved media paths never contain `..`, are never absolute, and cannot
/// escape the medium root. Backends should accept only this type when joining
/// to a mount point, cache directory, or URL root.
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

    #[error("media path escapes the medium root")]
    EscapesRoot,
}

impl RepoPath {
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

        Ok(Self(path.to_path_buf()))
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

impl MediaPath {
    /// Parse a final, already-resolved path relative to the medium root.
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

    /// The medium root, used as the base for repository paths.
    pub fn root() -> Self {
        Self(PathBuf::new())
    }

    /// Resolve a raw repository location against a validated base.
    ///
    /// `..` is allowed as long as it does not climb above the medium root.
    pub fn resolve(base: &MediaPath, location: &RepoPath) -> Result<Self, MediaPathError> {
        let mut normalized = base.0.clone();

        for component in location.0.components() {
            match component {
                Component::Normal(part) => normalized.push(part),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !normalized.pop() {
                        return Err(MediaPathError::EscapesRoot);
                    }
                }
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

    #[test]
    fn repo_path_allows_parent_segments() {
        let path = RepoPath::parse("../../packages/a.x86_64.rpm").expect("valid repo path");
        assert_eq!(path.as_path(), Path::new("../../packages/a.x86_64.rpm"));
    }

    #[test]
    fn resolves_shared_package_directory() {
        let base = MediaPath::parse("repo/oss").expect("valid base");
        let location = RepoPath::parse("../../packages/a.x86_64.rpm").expect("valid location");
        let resolved = MediaPath::resolve(&base, &location).expect("resolution should succeed");
        assert_eq!(resolved.as_path(), Path::new("packages/a.x86_64.rpm"));
    }

    #[test]
    fn resolves_from_medium_root() {
        let location = RepoPath::parse("repodata/repomd.xml").expect("valid location");
        let resolved =
            MediaPath::resolve(&MediaPath::root(), &location).expect("resolution should succeed");
        assert_eq!(resolved.as_path(), Path::new("repodata/repomd.xml"));
    }

    #[test]
    fn rejects_escape_above_medium_root() {
        let base = MediaPath::parse("repo/oss").expect("valid base");
        let location = RepoPath::parse("../../../etc/passwd").expect("valid location");
        assert_eq!(
            MediaPath::resolve(&base, &location),
            Err(MediaPathError::EscapesRoot)
        );
    }

    #[test]
    fn rejects_absolute_repo_path() {
        assert_eq!(
            RepoPath::parse("/etc/passwd"),
            Err(MediaPathError::Absolute)
        );
    }

    #[test]
    fn rejects_empty_repo_path() {
        assert_eq!(RepoPath::parse(""), Err(MediaPathError::Empty));
    }

    #[test]
    fn rejects_nul_in_repo_path() {
        assert_eq!(RepoPath::parse("repo\0data"), Err(MediaPathError::Nul));
    }
}
