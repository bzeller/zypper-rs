use thiserror::Error;

use crate::media_location::RepoLocation;
use crate::query::SolvableKind;
use crate::string_pool::IdString;
use solv::SolvId;

/// A stable handle to a libsolv solvable.
///
/// This is identity only. It does not own or cache metadata. The `pool_serial`
/// is taken from libsolv's `Pool` serial and must be compared with the current
/// pool before the reference is used for details, solving, locking, or download.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct SolvableRef {
    pub pool_serial: u64,
    pub id: SolvId,
}

#[derive(Debug, Error, Eq, PartialEq)]
/// Errors produced while validating a solvable reference.
pub enum SolvableRefError {
    #[error("stale solvable reference: expected pool serial {expected}, current {actual}")]
    Stale { expected: u64, actual: u64 },
}

impl SolvableRef {
    /// Creates a solvable reference for a pool generation.
    pub fn new(pool_serial: u64, id: SolvId) -> Self {
        Self { pool_serial, id }
    }

    /// Validate this reference against the current pool generation.
    pub fn validate(&self, current_pool_serial: u64) -> Result<(), SolvableRefError> {
        if self.pool_serial != current_pool_serial {
            return Err(SolvableRefError::Stale {
                expected: self.pool_serial,
                actual: current_pool_serial,
            });
        }

        Ok(())
    }
}

/// Repository alias as interned text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
/// Repository alias as interned text.
pub struct RepoAlias(pub IdString);

/// Transient display projection of a libsolv solvable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SolvableSummary {
    pub solvable: SolvableRef,
    pub name: IdString,
    pub evr: IdString,
    pub arch: IdString,
    pub kind: SolvableKind,
    pub repo: RepoAlias,
    pub installed: bool,
    pub summary: Option<IdString>,
}

/// Transient detailed projection, fetched only when a consumer needs it.
///
/// Dependency entries are canonical strings from libsolv (`pool_dep2str`),
/// interned into the app-wide pool. They are not parsed into Rust capability
/// structures and are not used for matching.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SolvableDetails {
    pub solvable: SolvableRef,
    pub location: RepoLocation,
    pub size: Option<u64>,
    pub provides: Vec<IdString>,
    pub requires: Vec<IdString>,
    pub recommends: Vec<IdString>,
    pub suggests: Vec<IdString>,
    pub supplements: Vec<IdString>,
    pub enhances: Vec<IdString>,
    pub conflicts: Vec<IdString>,
    pub obsoletes: Vec<IdString>,
    pub description: Option<IdString>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
/// Query attribute that produced a match.
pub enum MatchField {
    Name,
    Provides,
    Requires,
    Conflicts,
    Obsoletes,
    Recommends,
    Suggests,
    Summary,
    Description,
    File,
    Repo,
    Arch,
    Kind,
}

#[derive(Clone, Debug, Eq, PartialEq)]
/// A matched field and its optional value.
pub struct MatchedAttribute {
    pub field: MatchField,
    pub value: Option<IdString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
/// A query hit and optional match provenance.
pub struct QueryMatch {
    pub solvable: SolvableRef,
    pub matched: Option<MatchedAttribute>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
/// A set of query matches.
pub struct QueryResult {
    pub matches: Vec<QueryMatch>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::string_pool::StringPool;

    fn solvable(pool_serial: u64, raw_id: i32) -> SolvableRef {
        SolvableRef::new(pool_serial, SolvId::new(raw_id).expect("valid solv id"))
    }

    #[test]
    fn fresh_reference_validates() {
        let r = SolvableRef::new(7, SolvId::new(42).expect("valid id"));
        assert_eq!(r.validate(7), Ok(()));
    }

    #[test]
    fn stale_reference_is_rejected() {
        let r = SolvableRef::new(7, SolvId::new(42).expect("valid id"));
        assert_eq!(
            r.validate(8),
            Err(SolvableRefError::Stale {
                expected: 7,
                actual: 8
            })
        );
    }

    #[test]
    fn summary_keeps_identity_and_kind() {
        let pool = StringPool::new();
        let reference = solvable(1, 42);
        let summary = SolvableSummary {
            solvable: reference,
            name: pool.intern("vim"),
            evr: pool.intern("9.0-1"),
            arch: pool.intern("x86_64"),
            kind: SolvableKind::Package,
            repo: RepoAlias(pool.intern("oss")),
            installed: false,
            summary: Some(pool.intern("Vi IMproved")),
        };

        assert_eq!(summary.solvable, reference);
        assert_eq!(summary.kind, SolvableKind::Package);
    }

    #[test]
    fn query_result_starts_empty() {
        assert!(QueryResult::default().matches.is_empty());
    }
}
