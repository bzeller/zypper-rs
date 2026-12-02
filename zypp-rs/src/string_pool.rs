use lasso::{Spur, ThreadedRodeo};

/// A process-local, interned string identifier.
///
/// IDs are only meaningful with the [`StringPool`] that created them. They are
/// stable for the lifetime of the pool, but must never be serialized.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct IdString(Spur);

impl IdString {
    /// The raw process-local value. Useful for FFI boundary maps; never persist it.
    pub fn as_u32(self) -> u32 {
        self.0.into_inner().get()
    }
}

/// Application-wide string interner.
///
/// One pool is created by `ZyppApp` and shared by all rootfs contexts. The
/// underlying `lasso::ThreadedRodeo` supports concurrent interning from many
/// threads.
#[derive(Default)]
pub struct StringPool {
    inner: ThreadedRodeo,
}

impl StringPool {
    /// Creates an empty string pool.
    pub fn new() -> Self {
        Self::default()
    }

    /// Interns `value` and returns its stable process-local ID.
    pub fn intern(&self, value: &str) -> IdString {
        IdString(self.inner.get_or_intern(value))
    }

    /// Resolves an ID back to its string.
    pub fn resolve(&self, id: IdString) -> &str {
        self.inner.resolve(&id.0)
    }

    /// Resolves an ID if it belongs to this pool.
    pub fn try_resolve(&self, id: IdString) -> Option<&str> {
        self.inner.try_resolve(&id.0)
    }

    /// Returns the number of unique interned strings.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns true when no strings have been interned.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn interning_same_string_returns_same_id() {
        let pool = StringPool::new();
        let first = pool.intern("libc.so.6()(64bit)");
        let second = pool.intern("libc.so.6()(64bit)");
        assert_eq!(first, second);
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn distinct_strings_get_distinct_ids() {
        let pool = StringPool::new();
        let first = pool.intern("foo");
        let second = pool.intern("bar");
        assert_ne!(first, second);
        assert_eq!(pool.len(), 2);
    }

    #[test]
    fn resolves_ids_back_to_strings() {
        let pool = StringPool::new();
        let id = pool.intern("openSUSE");
        assert_eq!(pool.resolve(id), "openSUSE");
        assert_eq!(pool.try_resolve(id), Some("openSUSE"));
    }

    #[test]
    fn raw_ids_are_non_zero() {
        let pool = StringPool::new();
        let id = pool.intern("Rust");
        assert_ne!(id.as_u32(), 0);
    }

    #[test]
    fn interns_empty_string() {
        let pool = StringPool::new();
        let id = pool.intern("");
        assert_eq!(pool.resolve(id), "");
    }

    #[test]
    fn starts_empty() {
        let pool = StringPool::new();
        assert!(pool.is_empty());
        assert_eq!(pool.len(), 0);
    }

    #[test]
    fn concurrent_interning_returns_one_id() {
        let pool = Arc::new(StringPool::new());
        let mut handles = Vec::new();

        for _ in 0..8 {
            let pool = Arc::clone(&pool);
            handles.push(std::thread::spawn(move || pool.intern("same string")));
        }

        let ids: Vec<_> = handles
            .into_iter()
            .map(|handle| handle.join().expect("thread should not panic"))
            .collect();

        assert!(ids.windows(2).all(|pair| pair[0] == pair[1]));
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<StringPool>();
    }
}
