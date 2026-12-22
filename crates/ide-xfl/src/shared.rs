//! A value several copies of a document share until one of them changes it.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// Cloned without copying `T`; changed in place, or (while another clone holds it) in a copy
/// made then. Used as a `T`: `DerefMut` is what copies, so loops over many of these should
/// borrow one mutably only when they change it.
#[derive(Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }

    pub(crate) fn arc(&self) -> &Arc<T> {
        &self.0
    }

    /// Whether both are the same value, not only equal ones.
    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}

impl<T: Clone> Shared<T> {
    pub fn into_inner(self) -> T {
        Arc::try_unwrap(self.0).unwrap_or_else(|a| (*a).clone())
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: AsRef<[u8]>> AsRef<[u8]> for Shared<T> {
    fn as_ref(&self) -> &[u8] {
        (*self.0).as_ref()
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Self::same(self, other) || *self.0 == *other.0
    }
}

impl<T: Eq> Eq for Shared<T> {}

impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::Shared;

    #[test]
    fn copied_when_changed() {
        let mut a = Shared::new(vec![1, 2]);
        let b = a.clone();
        assert!(Shared::same(&a, &b));
        a.push(3);
        assert!(!Shared::same(&a, &b));
        assert_eq!((a.len(), b.len()), (3, 2));
        // Held by nobody else: in place.
        let at = a.as_ptr();
        a[0] = 7;
        assert_eq!(at, a.as_ptr());
        assert_eq!(a.into_inner(), [7, 2, 3]);
    }
}
