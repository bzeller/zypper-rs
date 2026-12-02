use std::fmt;
use std::path::{Component, Path, PathBuf};

use thiserror::Error;

/// The repository's path relative to a backend root.
///
/// For HTTP this is derived from the base URL path; for DVD/local media it is
/// the path on the mounted medium. It is metadata, not a resolved filesystem
/// path. Leading `/` is treated as the backend root.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct RepoBasePath(PathBuf);

/// A raw location from repository metadata, e.g. an RPM-MD `location href`.
///
/// It is relative to the repository base directory and may legitimately
/// contain `..` to reach a shared package tree above an architecture-specific
/// repository. It is not safe to join directly to a filesystem or URL root.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct RepoLocation(PathBuf);

/// A raw repository location together with its repository base.
///
/// Backends resolve this using their own root and containment rules:
/// HTTP keeps the same origin, DVD/local media stays inside the mount root,
/// and cache paths are derived from a cache key rather than this raw location.
#[derive(Clone, Copy, Debug)]
pub struct FileLocation<'a> {
    pub repo_base: &'a RepoBasePath,
    pub location: &'a RepoLocation,
}

#[derive(Debug, Error, Eq, PartialEq)]
/// Errors produced while parsing or resolving repository locations.
pub enum MediaLocationError {
    #[error("media location is empty")]
    Empty,

    #[error("media location contains a NUL byte")]
    Nul,

    #[error("media location must be relative")]
    Absolute,

    #[error("repository base path must not contain `..`")]
    ParentTraversal,

    #[error("media location escapes its backend root")]
    EscapesRoot,
}

impl RepoBasePath {
    /// Parse a repository base path. Empty input and `/` both mean the root.
    pub fn parse(value: &str) -> Result<Self, MediaLocationError> {
        if value.contains('\0') {
            return Err(MediaLocationError::Nul);
        }

        let path = Path::new(value);
        let mut normalized = PathBuf::new();

        for component in path.components() {
            match component {
                Component::RootDir | Component::CurDir => {}
                Component::Normal(part) => normalized.push(part),
                Component::ParentDir => return Err(MediaLocationError::ParentTraversal),
                Component::Prefix(_) => return Err(MediaLocationError::Absolute),
            }
        }

        Ok(Self(normalized))
    }

    /// Returns an empty path representing the backend root.
    pub fn root() -> Self {
        Self(PathBuf::new())
    }

    /// Returns the path as a `std::path::Path`.
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for RepoBasePath {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl fmt::Display for RepoBasePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

impl RepoLocation {
    /// Parses and validates the path, rejecting invalid components.
    pub fn parse(value: &str) -> Result<Self, MediaLocationError> {
        if value.is_empty() {
            return Err(MediaLocationError::Empty);
        }

        if value.contains('\0') {
            return Err(MediaLocationError::Nul);
        }

        let path = Path::new(value);
        if path.is_absolute() {
            return Err(MediaLocationError::Absolute);
        }

        Ok(Self(path.to_path_buf()))
    }

    /// Returns the path as a `std::path::Path`.
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for RepoLocation {
    fn as_ref(&self) -> &Path {
        self.as_path()
    }
}

impl fmt::Display for RepoLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.display())
    }
}

/// Lexically resolve a raw location against a repository base.
///
/// The result is relative to the backend root. `..` may cancel components of
/// the repository base (shared package trees), but may not climb above the
/// root. The backend still owns the real containment check:
///
/// - HTTP: keep the same scheme/host/port origin.
/// - DVD/local: canonicalize and verify the mount/access root.
/// - Cache: derive a separate `CachePath` from a key; never use this raw path
///   as a cache path.
pub fn resolve_relative_path(
    base: &RepoBasePath,
    location: &RepoLocation,
) -> Result<PathBuf, MediaLocationError> {
    let mut normalized = base.0.clone();

    for component in location.0.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(MediaLocationError::EscapesRoot);
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(MediaLocationError::Absolute);
            }
        }
    }

    if normalized.as_os_str().is_empty() {
        return Err(MediaLocationError::Empty);
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_base_from_absolute_medium_path() {
        let base = RepoBasePath::parse("/leap15/repos/repo-x86").expect("valid base");
        assert_eq!(base.as_path(), Path::new("leap15/repos/repo-x86"));
    }

    #[test]
    fn parses_repo_root() {
        let base = RepoBasePath::parse("/").expect("valid base");
        assert_eq!(base.as_path(), Path::new(""));
    }

    #[test]
    fn rejects_parent_in_repo_base() {
        assert_eq!(
            RepoBasePath::parse("repo/../other"),
            Err(MediaLocationError::ParentTraversal)
        );
    }

    #[test]
    fn repo_location_allows_parent_segments() {
        let location =
            RepoLocation::parse("../packages/a.x86_64.rpm").expect("valid repo location");
        assert_eq!(location.as_path(), Path::new("../packages/a.x86_64.rpm"));
    }

    #[test]
    fn resolves_dvd_repo_path() {
        let base = RepoBasePath::parse("/updates").expect("valid base");
        let location = RepoLocation::parse("repodata/repomd.xml").expect("valid location");
        let resolved = resolve_relative_path(&base, &location).expect("resolution should succeed");
        assert_eq!(resolved, PathBuf::from("updates/repodata/repomd.xml"));
    }

    #[test]
    fn resolves_dvd_shared_package_tree() {
        let base = RepoBasePath::parse("/updates").expect("valid base");
        let location = RepoLocation::parse("../packages/a.x86_64.rpm").expect("valid location");
        let resolved = resolve_relative_path(&base, &location).expect("resolution should succeed");
        assert_eq!(resolved, PathBuf::from("packages/a.x86_64.rpm"));
    }

    #[test]
    fn resolves_http_repo_path_above_repo_base() {
        let base = RepoBasePath::parse("/leap15/repos/repo-x86").expect("valid base");
        let location = RepoLocation::parse("../packages/a.x86_64.rpm").expect("valid location");
        let resolved = resolve_relative_path(&base, &location).expect("resolution should succeed");
        assert_eq!(
            resolved,
            PathBuf::from("leap15/repos/packages/a.x86_64.rpm")
        );
    }

    #[test]
    fn resolves_shared_package_tree() {
        let base = RepoBasePath::parse("repo/oss").expect("valid base");
        let location = RepoLocation::parse("../../packages/a.x86_64.rpm").expect("valid location");
        let resolved = resolve_relative_path(&base, &location).expect("resolution should succeed");
        assert_eq!(resolved, PathBuf::from("packages/a.x86_64.rpm"));
    }

    #[test]
    fn resolves_from_repo_root() {
        let base = RepoBasePath::root();
        let location = RepoLocation::parse("repodata/repomd.xml").expect("valid location");
        let resolved = resolve_relative_path(&base, &location).expect("resolution should succeed");
        assert_eq!(resolved, PathBuf::from("repodata/repomd.xml"));
    }

    #[test]
    fn rejects_escape_above_backend_root() {
        let base = RepoBasePath::parse("repo/oss").expect("valid base");
        let location = RepoLocation::parse("../../../etc/passwd").expect("valid location");
        assert_eq!(
            resolve_relative_path(&base, &location),
            Err(MediaLocationError::EscapesRoot)
        );
    }

    #[test]
    fn rejects_absolute_repo_location() {
        assert_eq!(
            RepoLocation::parse("/etc/passwd"),
            Err(MediaLocationError::Absolute)
        );
    }

    #[test]
    fn rejects_empty_repo_location() {
        assert_eq!(RepoLocation::parse(""), Err(MediaLocationError::Empty));
    }

    #[test]
    fn rejects_nul_in_repo_location() {
        assert_eq!(
            RepoLocation::parse("repo\0data"),
            Err(MediaLocationError::Nul)
        );
    }
}
