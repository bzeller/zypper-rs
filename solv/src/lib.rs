use std::num::NonZeroI32;

/// A libsolv solvable ID.
///
/// This is a positive index into `pool->solvables`. libsolv also uses:
///
/// - `0` for `noId`
/// - `-1` for `SOLVID_META` (repodata metadata, not a solvable)
/// - negative IDs for negated rule literals
///
/// None of those are solvable IDs, so `SolvId` rejects them. If we later need
/// to represent rule literals or metadata sentinels, use a separate type.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct SolvId(NonZeroI32);

impl SolvId {
    /// Creates a positive solvable ID, rejecting zero and negatives.
    pub fn new(raw: i32) -> Option<Self> {
        if raw <= 0 {
            return None;
        }
        NonZeroI32::new(raw).map(Self)
    }

    /// Returns the raw libsolv ID.
    pub fn as_i32(self) -> i32 {
        self.0.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_not_a_valid_id() {
        assert_eq!(SolvId::new(0), None);
    }

    #[test]
    fn positive_ids_round_trip() {
        let id = SolvId::new(42).expect("valid id");
        assert_eq!(id.as_i32(), 42);
    }

    #[test]
    fn negative_ids_are_rejected() {
        // Solvable IDs are positive indices into the pool. Negative libsolv
        // IDs belong to relation/queue encodings, not to SolvId.
        assert_eq!(SolvId::new(-7), None);
        assert_eq!(SolvId::new(-1), None); // SOLVID_META
    }
}
