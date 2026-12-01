//! Zero-cost marker for values that have passed validation.

use crate::{DnfQuery, QueryBuilder};
use std::fmt;
use std::ops::Deref;

/// A builder or query that has passed validation against a target type.
///
/// Returned by [`QueryBuilder::validate`] and [`DnfQuery::validate`]. Wrapping
/// makes the validated state explicit: a `Validated<QueryBuilder>` can only be
/// turned into a query with [`build`](Self::build), so conditions cannot be
/// appended after validation (the chaining hole described by `REVIEW.md` W2).
#[derive(Debug, Clone, PartialEq)]
pub struct Validated<T>(pub(crate) T);

impl<T> Validated<T> {
    pub(crate) fn new(inner: T) -> Self {
        Self(inner)
    }
}

impl Validated<QueryBuilder> {
    /// Builds the validated query.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), dnf::DnfError> {
    /// # #[cfg(feature = "derive")]
    /// # {
    /// use dnf::{DnfEvaluable, DnfQuery, Op};
    ///
    /// #[derive(DnfEvaluable)]
    /// struct User { age: u32 }
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18))
    ///     .validate::<User>()?
    ///     .build();
    /// assert_eq!(query.len(), 1);
    /// # }
    /// # Ok::<(), dnf::DnfError>(())
    /// # }
    /// ```
    #[must_use]
    pub fn build(self) -> DnfQuery {
        self.0.build()
    }
}

impl Validated<DnfQuery> {
    /// Returns the validated query.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), dnf::DnfError> {
    /// # #[cfg(feature = "derive")]
    /// # {
    /// use dnf::{DnfEvaluable, DnfQuery, Op};
    ///
    /// #[derive(DnfEvaluable)]
    /// struct User { age: u32 }
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18))
    ///     .build()
    ///     .validate::<User>()?
    ///     .into_inner();
    /// assert_eq!(query.len(), 1);
    /// # }
    /// # Ok::<(), dnf::DnfError>(())
    /// # }
    /// ```
    #[must_use]
    pub fn into_inner(self) -> DnfQuery {
        self.0
    }
}

impl Deref for Validated<DnfQuery> {
    type Target = DnfQuery;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl fmt::Display for Validated<DnfQuery> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}
