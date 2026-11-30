use crate::{DnfValue, Value};
use std::cmp::Ordering;
use std::fmt;

/// Direction of an ordered comparison.
///
/// With [`Op::is_inverse`] this forms the four ordering operators: `Greater` +
/// `false` = `>`, `Greater` + `true` = `<=`, `Less` + `false` = `<`, `Less` +
/// `true` = `>=`.
///
/// # Examples
///
/// ```
/// use dnf::{ComparisonOrdering, Op};
/// use dnf::BaseOperator;
///
/// assert_eq!(Op::GT.base(), &BaseOperator::Comparison(ComparisonOrdering::Greater));
/// assert_eq!(Op::LT.base(), &BaseOperator::Comparison(ComparisonOrdering::Less));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ComparisonOrdering {
    /// `>` when not inverse, `<=` when inverse.
    Greater,
    /// `<` when not inverse, `>=` when inverse.
    Less,
}

/// Underlying operator without negation.
///
/// Pair with [`Op::is_inverse`] to get the surface operator name (`CONTAINS` vs
/// `NOT CONTAINS`). Use [`Op::base`] to extract it from an [`Op`].
///
/// `#[non_exhaustive]`: new variants may be added without a major bump.
///
/// # Examples
///
/// ```
/// use dnf::{BaseOperator, Op};
///
/// assert_eq!(Op::EQ.base(), &BaseOperator::Eq);
/// assert_eq!(Op::NE.base(), &BaseOperator::Eq);
/// assert!(Op::NE.is_inverse());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum BaseOperator {
    /// Equality (`==`, or `!=` when inverse).
    Eq,
    /// Ordered comparison along the given direction.
    Comparison(ComparisonOrdering),
    /// Substring containment for strings.
    Contains,
    /// Prefix match for strings.
    StartsWith,
    /// Suffix match for strings.
    EndsWith,
    /// Collection contains every required value.
    AllOf,
    /// Collection contains any required value.
    AnyOf,
    /// Inclusive range check `[min, max]`.
    Between,
    /// User-supplied operator resolved via [`OpRegistry`](crate::OpRegistry).
    Custom(Box<str>),
}

/// A query operator with an optional negation flag.
///
/// Pairs a [`BaseOperator`] with an `inverse` bit, so negations like `NOT
/// CONTAINS` and `!=` share the evaluation logic of their non-negated form.
/// Build via the constants ([`Op::EQ`], [`Op::GT`]) or [`Op::custom`].
///
/// # Examples
///
/// ```
/// use dnf::Op;
///
/// assert!(!Op::EQ.is_inverse());
/// assert!(Op::NE.is_inverse());
/// assert_eq!(Op::EQ.base(), Op::NE.base());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Op {
    pub(crate) base: BaseOperator,
    pub(crate) inverse: bool,
}

/// Outcome of interpreting a `BETWEEN` operand for a scalar field.
///
/// The three outcomes differ in how `inverse` applies:
/// [`Inapplicable`](Self::Inapplicable) is a hard `false` (even for `NOT
/// BETWEEN`), [`Empty`](Self::Empty) is a real range containing nothing (so
/// `NOT BETWEEN` is `true`), and [`Bounds`](Self::Bounds) is the inclusive
/// check.
enum BetweenRange<T> {
    /// The operand is not a numeric array with at least two bounds.
    Inapplicable,
    /// A well-formed range that clamps to empty for the field's type (e.g. a
    /// negative bound on an unsigned field).
    Empty,
    /// An inclusive `[min, max]` range.
    Bounds(T, T),
}

impl Op {
    /// The equality operator (`==`).
    pub const EQ: Self = Self {
        base: BaseOperator::Eq,
        inverse: false,
    };
    /// The inequality operator (`!=`).
    pub const NE: Self = Self {
        base: BaseOperator::Eq,
        inverse: true,
    };
    /// The greater-than operator (`>`).
    pub const GT: Self = Self {
        base: BaseOperator::Comparison(ComparisonOrdering::Greater),
        inverse: false,
    };
    /// The less-than-or-equal operator (`<=`).
    pub const LTE: Self = Self {
        base: BaseOperator::Comparison(ComparisonOrdering::Greater),
        inverse: true,
    };
    /// The less-than operator (`<`).
    pub const LT: Self = Self {
        base: BaseOperator::Comparison(ComparisonOrdering::Less),
        inverse: false,
    };
    /// The greater-than-or-equal operator (`>=`).
    pub const GTE: Self = Self {
        base: BaseOperator::Comparison(ComparisonOrdering::Less),
        inverse: true,
    };
    /// Substring containment for strings (`CONTAINS`).
    pub const CONTAINS: Self = Self {
        base: BaseOperator::Contains,
        inverse: false,
    };
    /// Negated [`CONTAINS`](Self::CONTAINS) (`NOT CONTAINS`).
    pub const NOT_CONTAINS: Self = Self {
        base: BaseOperator::Contains,
        inverse: true,
    };
    /// Prefix match for strings (`STARTS WITH`).
    pub const STARTS_WITH: Self = Self {
        base: BaseOperator::StartsWith,
        inverse: false,
    };
    /// Negated [`STARTS_WITH`](Self::STARTS_WITH) (`NOT STARTS WITH`).
    pub const NOT_STARTS_WITH: Self = Self {
        base: BaseOperator::StartsWith,
        inverse: true,
    };
    /// Suffix match for strings (`ENDS WITH`).
    pub const ENDS_WITH: Self = Self {
        base: BaseOperator::EndsWith,
        inverse: false,
    };
    /// Negated [`ENDS_WITH`](Self::ENDS_WITH) (`NOT ENDS WITH`).
    pub const NOT_ENDS_WITH: Self = Self {
        base: BaseOperator::EndsWith,
        inverse: true,
    };
    /// Subset check: every required value is present in the field (`ALL OF`).
    pub const ALL_OF: Self = Self {
        base: BaseOperator::AllOf,
        inverse: false,
    };
    /// Negated [`ALL_OF`](Self::ALL_OF) (`NOT ALL OF`).
    pub const NOT_ALL_OF: Self = Self {
        base: BaseOperator::AllOf,
        inverse: true,
    };
    /// Membership check: the field contains at least one of the values (`ANY OF`, `IN`).
    pub const ANY_OF: Self = Self {
        base: BaseOperator::AnyOf,
        inverse: false,
    };
    /// Negated [`ANY_OF`](Self::ANY_OF) (`NOT ANY OF`, `NOT IN`).
    pub const NOT_ANY_OF: Self = Self {
        base: BaseOperator::AnyOf,
        inverse: true,
    };
    /// Inclusive range check (`BETWEEN [min, max]`).
    pub const BETWEEN: Self = Self {
        base: BaseOperator::Between,
        inverse: false,
    };
    /// Negated [`BETWEEN`](Self::BETWEEN) (`NOT BETWEEN [min, max]`).
    pub const NOT_BETWEEN: Self = Self {
        base: BaseOperator::Between,
        inverse: true,
    };

    /// Constructs a custom operator referenced by `name`.
    ///
    /// Must be registered on the query's [`OpRegistry`](crate::OpRegistry)
    /// before evaluation; an unregistered custom operator evaluates to `false`.
    pub fn custom(name: impl Into<Box<str>>) -> Self {
        Self {
            base: BaseOperator::Custom(name.into()),
            inverse: false,
        }
    }

    /// Constructs the negated form of a custom operator.
    ///
    /// Like [`custom`](Self::custom) but with the inverse flag set, so the
    /// registered evaluator's result is negated.
    pub fn not_custom(name: impl Into<Box<str>>) -> Self {
        Self {
            base: BaseOperator::Custom(name.into()),
            inverse: true,
        }
    }

    /// Returns the custom operator's name, or [`None`] for built-in operators.
    pub fn custom_name(&self) -> Option<&str> {
        match &self.base {
            BaseOperator::Custom(name) => Some(name),
            _ => None,
        }
    }

    /// Returns `true` if this is a custom operator.
    pub fn is_custom(&self) -> bool {
        matches!(self.base, BaseOperator::Custom(_))
    }

    /// Returns the underlying [`BaseOperator`], stripped of the negation flag.
    ///
    /// For example, both [`Op::EQ`] and [`Op::NE`] return [`BaseOperator::Eq`].
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{BaseOperator, Op};
    ///
    /// assert_eq!(Op::EQ.base(), &BaseOperator::Eq);
    /// assert_eq!(Op::NE.base(), &BaseOperator::Eq);
    /// ```
    pub fn base(&self) -> &BaseOperator {
        &self.base
    }

    /// Returns `true` if the operator is the negated form (e.g.
    /// [`Op::NE`], [`Op::NOT_CONTAINS`]).
    pub fn is_inverse(&self) -> bool {
        self.inverse
    }

    // ==================== Type-specific scalar functions ====================

    /// Resolves an ordered comparison, or `None` when the operands are incomparable.
    ///
    /// Callers must bail out with `false` on `None` *before* applying `inverse`;
    /// otherwise `>=` (the inverse of `<`) would hold for operands that have no order.
    #[inline]
    fn ordered(cmp: Option<Ordering>, which: &ComparisonOrdering) -> Option<bool> {
        let want = match which {
            ComparisonOrdering::Greater => Ordering::Greater,
            ComparisonOrdering::Less => Ordering::Less,
        };
        cmp.map(|ord| ord == want)
    }

    /// Resolves a `BETWEEN` operand to inclusive `i64` bounds.
    ///
    /// A non-numeric or too-short array is
    /// [`Inapplicable`](BetweenRange::Inapplicable); a range that clamps to
    /// empty for `i64` (a lower bound above `i64::MAX`) is
    /// [`Empty`](BetweenRange::Empty).
    #[inline]
    fn between_range_i64(value: &Value) -> BetweenRange<i64> {
        match value {
            Value::IntArray(arr) if arr.len() >= 2 => BetweenRange::Bounds(arr[0], arr[1]),
            Value::UintArray(arr) if arr.len() >= 2 => {
                // Lower bound above i64::MAX leaves no i64 in range; upper bound
                // above it is clamped.
                let Ok(min) = i64::try_from(arr[0]) else {
                    return BetweenRange::Empty;
                };
                BetweenRange::Bounds(min, i64::try_from(arr[1]).unwrap_or(i64::MAX))
            }
            Value::FloatArray(arr) if arr.len() >= 2 => {
                // Ceil the lower and floor the upper bound: plain `as i64`
                // truncates toward zero, letting e.g. `10 BETWEEN [10.7, 100]`
                // stay true on an int field.
                let min_f = arr[0].ceil();
                let max_f = arr[1].floor();
                if min_f.is_nan() || max_f.is_nan() {
                    // NaN bound is malformed. (±inf saturates via `as i64`.)
                    return BetweenRange::Inapplicable;
                }
                // Nearest f64 to i64::MAX is 2^63; a lower bound at or above it
                // leaves no i64 in range.
                if min_f >= 9223372036854775808.0 {
                    return BetweenRange::Empty;
                }
                // `as i64` saturates, clamping very negative minima to i64::MIN.
                let min = min_f.max(-9223372036854775808.0) as i64;
                let max = max_f as i64;
                if min > max {
                    return BetweenRange::Empty;
                }
                BetweenRange::Bounds(min, max)
            }
            _ => BetweenRange::Inapplicable,
        }
    }

    /// Resolves a `BETWEEN` operand to inclusive `u64` bounds.
    ///
    /// The unsigned mirror of [`between_range_i64`](Self::between_range_i64):
    /// negative bounds are clamped, or yield [`Empty`](BetweenRange::Empty) when
    /// they leave no `u64` in range.
    #[inline]
    fn between_range_u64(value: &Value) -> BetweenRange<u64> {
        match value {
            Value::UintArray(arr) if arr.len() >= 2 => BetweenRange::Bounds(arr[0], arr[1]),
            Value::IntArray(arr) if arr.len() >= 2 => {
                // A negative lower bound is clamped to 0; a negative upper bound
                // leaves no u64 in range.
                let min = u64::try_from(arr[0]).unwrap_or(0);
                let Ok(max) = u64::try_from(arr[1]) else {
                    return BetweenRange::Empty;
                };
                BetweenRange::Bounds(min, max)
            }
            Value::FloatArray(arr) if arr.len() >= 2 => {
                // Ceil the lower and floor the upper bound: plain `as u64`
                // truncates toward zero, letting `5 BETWEEN [5.1, 10]` stay true
                // on a uint field. `as u64` saturates, clamping a negative lower
                // bound to 0.
                let min_f = arr[0].ceil();
                let max_f = arr[1].floor();
                if min_f.is_nan() || max_f.is_nan() {
                    // NaN bound is malformed. (+inf saturates via `as u64`.)
                    return BetweenRange::Inapplicable;
                }
                // A negative upper bound leaves no u64 in range.
                if max_f < 0.0 {
                    return BetweenRange::Empty;
                }
                // Nearest f64 to u64::MAX is 2^64; a lower bound at or above it
                // leaves no u64 in range.
                if min_f >= 18446744073709551616.0 {
                    return BetweenRange::Empty;
                }
                let min = min_f.max(0.0) as u64;
                let max = max_f as u64;
                if min > max {
                    return BetweenRange::Empty;
                }
                BetweenRange::Bounds(min, max)
            }
            _ => BetweenRange::Inapplicable,
        }
    }

    /// Resolves a `BETWEEN` operand to inclusive `f64` bounds for cross-type
    /// comparison. Any well-formed numeric range extracts, so this never yields
    /// [`Empty`](BetweenRange::Empty).
    #[inline]
    fn between_range_f64(value: &Value) -> BetweenRange<f64> {
        match value {
            Value::IntArray(arr) if arr.len() >= 2 => {
                BetweenRange::Bounds(arr[0] as f64, arr[1] as f64)
            }
            Value::UintArray(arr) if arr.len() >= 2 => {
                BetweenRange::Bounds(arr[0] as f64, arr[1] as f64)
            }
            Value::FloatArray(arr) if arr.len() >= 2 => BetweenRange::Bounds(arr[0], arr[1]),
            _ => BetweenRange::Inapplicable,
        }
    }

    /// Resolves a `BETWEEN` operand into an [`f32`] range.
    ///
    /// Mirrors [`between_range_f64`](Self::between_range_f64) but narrows the
    /// bounds to [`f32`] to compare in the same precision as an `f32` field. A
    /// too-short array is [`Inapplicable`](BetweenRange::Inapplicable).
    #[inline]
    fn between_range_f32(value: &Value) -> BetweenRange<f32> {
        match value {
            Value::IntArray(arr) if arr.len() >= 2 => {
                BetweenRange::Bounds(arr[0] as f32, arr[1] as f32)
            }
            Value::UintArray(arr) if arr.len() >= 2 => {
                BetweenRange::Bounds(arr[0] as f32, arr[1] as f32)
            }
            Value::FloatArray(arr) if arr.len() >= 2 => {
                BetweenRange::Bounds(arr[0] as f32, arr[1] as f32)
            }
            _ => BetweenRange::Inapplicable,
        }
    }

    /// Applies a string operator (`CONTAINS` / `STARTS WITH` / `ENDS WITH`) to a
    /// stringified scalar field.
    ///
    /// A [`Value::None`] operand (an unresolvable reference) never matches: it
    /// renders as `""`, which every string contains/starts/ends with. The guard
    /// lives here once. Non-string operators yield `false`.
    #[inline]
    fn str_match(op: &BaseOperator, haystack: &str, value: &Value) -> bool {
        value
            .as_comparable_str()
            .is_some_and(|needle| Self::str_apply(op, haystack, needle.as_ref()))
    }

    /// Applies a resolved string operator to an already-extracted needle.
    ///
    /// Operators that are not string operators yield `false`.
    #[inline]
    fn str_apply(op: &BaseOperator, haystack: &str, needle: &str) -> bool {
        match op {
            BaseOperator::Contains => haystack.contains(needle),
            BaseOperator::StartsWith => haystack.starts_with(needle),
            BaseOperator::EndsWith => haystack.ends_with(needle),
            _ => false,
        }
    }

    /// Compare a string field against a query value.
    #[inline]
    pub(crate) fn scalar_str(&self, field: &str, value: &Value) -> bool {
        let result = match &self.base {
            BaseOperator::Eq => field == value,
            BaseOperator::Comparison(ord) => match Self::ordered(field.partial_cmp(value), ord) {
                Some(r) => r,
                None => return false,
            },
            BaseOperator::Contains | BaseOperator::StartsWith | BaseOperator::EndsWith => {
                Self::str_match(&self.base, field, value)
            }
            // A scalar is a one-element collection, so membership delegates to
            // the shared iterator path. The string arms keep a borrowed-`&str`
            // fast path to stay allocation-free (the generic path allocates a
            // `Value` per option).
            BaseOperator::AnyOf => match value {
                Value::StringArray(opts) => opts.iter().any(|s| s.as_ref() == field),
                Value::StringSet(opts) => opts.contains(field),
                _ => Self::iter_any_of(std::iter::once(&field), value),
            },
            BaseOperator::AllOf => match value {
                Value::StringArray(req) => req.iter().all(|s| s.as_ref() == field),
                Value::StringSet(req) => match req.len() {
                    0 => true,
                    1 => req.contains(field),
                    _ => false,
                },
                _ => Self::iter_all_of(std::iter::once(&field), value),
            },
            BaseOperator::Between => return false,
            BaseOperator::Custom(_) => return false, // Custom ops handled at query level
        };
        self.inverse ^ result
    }

    /// Compares a numeric `field` against a query `value` for every scalar
    /// operator, shared across `i64` / `u64` / `f64` / `f32`.
    ///
    /// `resolve` maps a `BETWEEN` operand to the type-specific range; every
    /// other arm is generic over the field type's `PartialEq`/`PartialOrd<Value>`
    /// (and `Display`) impls. String operators resolve the needle before
    /// formatting `field`, so a non-string operand costs no allocation.
    #[inline]
    fn scalar_num<T>(
        &self,
        field: T,
        value: &Value,
        resolve: impl Fn(&Value) -> BetweenRange<T>,
    ) -> bool
    where
        T: PartialOrd + PartialEq<Value> + PartialOrd<Value> + std::fmt::Display + DnfValue,
    {
        let result = match &self.base {
            BaseOperator::Eq => field == *value,
            BaseOperator::Comparison(ord) => match Self::ordered(field.partial_cmp(value), ord) {
                Some(r) => r,
                None => return false,
            },
            BaseOperator::Contains | BaseOperator::StartsWith | BaseOperator::EndsWith => {
                value.as_comparable_str().is_some_and(|needle| {
                    Self::str_apply(&self.base, &field.to_string(), needle.as_ref())
                })
            }
            BaseOperator::Between => match resolve(value) {
                // Inapplicable is false regardless of inversion; an empty range
                // is real, so the `inverse` xor below makes NOT BETWEEN true.
                BetweenRange::Inapplicable => return false,
                BetweenRange::Empty => false,
                BetweenRange::Bounds(min, max) => field >= min && field <= max,
            },
            BaseOperator::AnyOf => Self::iter_any_of(std::iter::once(&field), value),
            BaseOperator::AllOf => Self::iter_all_of(std::iter::once(&field), value),
            BaseOperator::Custom(_) => return false,
        };
        self.inverse ^ result
    }

    /// Compare a signed integer field against a query value.
    #[inline]
    pub(crate) fn scalar_int(&self, field: i64, value: &Value) -> bool {
        self.scalar_num(field, value, Self::between_range_i64)
    }

    /// Compare an unsigned integer field against a query value.
    #[inline]
    pub(crate) fn scalar_uint(&self, field: u64, value: &Value) -> bool {
        self.scalar_num(field, value, Self::between_range_u64)
    }

    /// Compare a float field against a query value.
    #[inline]
    pub(crate) fn scalar_float(&self, field: f64, value: &Value) -> bool {
        self.scalar_num(field, value, Self::between_range_f64)
    }

    /// Compares an [`f32`] field against a query value in [`f32`] precision.
    ///
    /// The field is *not* widened to [`f64`]; the operand is narrowed to [`f32`]
    /// instead, so the field compares in the precision it was stored with.
    /// `0.1_f32` matches `== 0.1` whether the operand came as an `f32` literal
    /// (builder) or an `f64` parsed from `"0.1"` (parser). Widening both to
    /// [`f64`] would expose the ~1.5e-9 gap and wrongly fail.
    #[inline]
    pub(crate) fn scalar_f32(&self, field: f32, value: &Value) -> bool {
        self.scalar_num(field, value, Self::between_range_f32)
    }

    /// Compare a boolean field against a query value.
    #[inline]
    pub(crate) fn scalar_bool(&self, field: bool, value: &Value) -> bool {
        let result = match &self.base {
            BaseOperator::Eq => field == *value,
            // Bool comparison: true > false
            BaseOperator::Comparison(ord) => match Self::ordered(field.partial_cmp(value), ord) {
                Some(r) => r,
                None => return false,
            },
            // String ops on bool don't make sense
            BaseOperator::Contains | BaseOperator::StartsWith | BaseOperator::EndsWith => {
                return false;
            }
            BaseOperator::AnyOf => Self::iter_any_of(std::iter::once(&field), value),
            BaseOperator::AllOf => Self::iter_all_of(std::iter::once(&field), value),
            BaseOperator::Between => return false,
            BaseOperator::Custom(_) => return false,
        };
        self.inverse ^ result
    }

    /// Applies the operator to an iterator of field values.
    ///
    /// Used by [`DnfField`](crate::DnfField) impls for collection fields (`Vec<T>`,
    /// `HashSet<T>`); the iterator yields item references of a type implementing
    /// [`DnfValue`], which compares against [`Value`] without an intermediate
    /// `Value` wrapper.
    ///
    /// `BETWEEN` returns `false` for collections (it is scalar). Custom operators
    /// are dispatched at the [`DnfQuery`](crate::DnfQuery) level via the registry.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{Op, Value};
    ///
    /// let tags = ["rust", "queries", "dnf"];
    /// assert!(Op::ANY_OF.any(tags.iter(), &Value::from(vec!["rust", "go"])));
    /// assert!(!Op::ANY_OF.any(tags.iter(), &Value::from(vec!["python", "java"])));
    /// ```
    pub fn any<'a, I, T>(&self, mut field_iter: I, query_value: &Value) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
    {
        let result = match &self.base {
            BaseOperator::Eq => Self::iter_eq(field_iter, query_value),
            BaseOperator::Comparison(_) => return false, // not for collections
            BaseOperator::Contains => field_iter.any(|item| item == query_value),
            BaseOperator::StartsWith => return false, // not for collections
            BaseOperator::EndsWith => return false,   // not for collections
            BaseOperator::AllOf => Self::iter_all_of(field_iter, query_value),
            BaseOperator::AnyOf => Self::iter_any_of(field_iter, query_value),
            BaseOperator::Between => return false, // scalar only
            BaseOperator::Custom(_) => return false,
        };

        self.inverse ^ result
    }

    /// Returns `true` if the collection has exactly one element equal to the value.
    fn iter_eq<'a, I, T>(mut field_iter: I, query_value: &Value) -> bool
    where
        I: Iterator<Item = &'a T>,
        T: 'a + DnfValue,
    {
        if let Some(first) = field_iter.next() {
            // More than one element can't equal a single value.
            if field_iter.next().is_some() {
                false
            } else {
                first == query_value
            }
        } else {
            false
        }
    }

    /// Returns `true` if every distinct query value exists in the field.
    ///
    /// Duplicate query values are ignored. O(n*m) in field and required sizes,
    /// with no allocation for the numeric specializations; tuned for small m.
    fn iter_all_of<'a, I, T>(field_iter: I, query_value: &Value) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
    {
        match query_value {
            // Strings
            Value::StringArray(req) => Self::all_of_strs(field_iter, req.iter()),
            Value::StringSet(req) => Self::all_of_strs(field_iter, req.iter()),

            // Integers
            Value::IntArray(req) => Self::all_of_ints(field_iter, req.iter().copied()),
            Value::IntSet(req) => Self::all_of_ints(field_iter, req.iter().copied()),
            Value::UintArray(req) => Self::all_of_uints(field_iter, req.iter().copied()),
            Value::UintSet(req) => Self::all_of_uints(field_iter, req.iter().copied()),

            // Floats
            Value::FloatArray(req) => Self::all_of_floats(field_iter, req.iter().copied()),

            // Bools
            Value::BoolArray(req) => Self::all_of_bools(field_iter, req.iter().copied()),
            Value::BoolSet(req) => Self::all_of_bools(field_iter, req.iter().copied()),

            // Single value.
            _ => field_iter.clone().any(|item| item == query_value),
        }
    }

    /// Helper for ALL OF with string values.
    ///
    /// String field items are compared as borrowed `&str`, so no `Value` is
    /// allocated per required element. Non-string items fall back to the
    /// cross-type `PartialEq<Value>` comparison.
    fn all_of_strs<'a, 'b, I, T, R, S>(field_iter: I, mut required: R) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
        R: Iterator<Item = &'b S>,
        S: 'b + AsRef<str> + ?Sized,
    {
        required.all(|req| {
            let req = req.as_ref();
            field_iter.clone().any(|item| match item.as_dnf_str() {
                Some(found) => found == req,
                None => item == &Value::from(req),
            })
        })
    }

    /// Helper for ALL OF with i64 values.
    fn all_of_ints<'a, I, T, R>(field_iter: I, mut required: R) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
        R: Iterator<Item = i64>,
    {
        required.all(|req| field_iter.clone().any(|item| item == &Value::Int(req)))
    }

    /// Helper for ALL OF with u64 values.
    fn all_of_uints<'a, I, T, R>(field_iter: I, mut required: R) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
        R: Iterator<Item = u64>,
    {
        required.all(|req| field_iter.clone().any(|item| item == &Value::Uint(req)))
    }

    /// Helper for ALL OF with f64 values.
    fn all_of_floats<'a, I, T, R>(field_iter: I, mut required: R) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
        R: Iterator<Item = f64>,
    {
        required.all(|req| field_iter.clone().any(|item| item == &Value::Float(req)))
    }

    /// Helper for ALL OF with bool values.
    fn all_of_bools<'a, I, T, R>(field_iter: I, required: R) -> bool
    where
        I: Iterator<Item = &'a T>,
        T: 'a + DnfValue,
        R: Iterator<Item = bool>,
    {
        // Bool: at most 2 distinct values
        let mut need_true = false;
        let mut need_false = false;
        for b in required {
            if b {
                need_true = true;
            } else {
                need_false = true;
            }
            if need_false && need_true {
                break;
            }
        }
        if !need_true && !need_false {
            return true; // empty required
        }

        let mut found_true = !need_true;
        let mut found_false = !need_false;

        for field_item in field_iter {
            if need_true && !found_true && field_item == &Value::Bool(true) {
                found_true = true;
            }
            if need_false && !found_false && field_item == &Value::Bool(false) {
                found_false = true;
            }
            if found_true && found_false {
                return true;
            }
        }
        found_true && found_false
    }

    /// Returns `true` if any field value equals any of the options.
    ///
    /// String field items are compared as borrowed `&str`; a `StringSet`
    /// operand additionally uses `HashSet::contains`. Non-string items fall
    /// back to the cross-type `PartialEq<Value>` comparison.
    fn iter_any_of<'a, I, T>(mut field_iter: I, query_value: &Value) -> bool
    where
        I: Iterator<Item = &'a T> + Clone,
        T: 'a + DnfValue,
    {
        match query_value {
            Value::StringArray(opts) => field_iter.any(|item| {
                opts.iter().any(|opt| match item.as_dnf_str() {
                    Some(s) => s == opt.as_ref(),
                    None => item == &Value::from(opt.as_ref()),
                })
            }),
            Value::StringSet(opts) => field_iter.any(|item| match item.as_dnf_str() {
                Some(s) => opts.contains(s),
                None => opts.iter().any(|opt| item == &Value::from(opt.as_ref())),
            }),

            Value::IntArray(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Int(opt)))
            }
            Value::IntSet(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Int(opt)))
            }
            Value::UintArray(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Uint(opt)))
            }
            Value::UintSet(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Uint(opt)))
            }
            Value::FloatArray(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Float(opt)))
            }
            Value::BoolArray(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Bool(opt)))
            }
            Value::BoolSet(opts) => {
                field_iter.any(|item| opts.iter().any(|&opt| item == &Value::Bool(opt)))
            }

            // Single value
            _ => field_iter.any(|item| item == query_value),
        }
    }

    /// Returns a copy of this operator with `inverse` set to the given value.
    ///
    /// Useful for nested fields: iterate with the base operator, then invert at
    /// the end.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{Op, BaseOperator, ComparisonOrdering};
    ///
    /// let op = Op::EQ;
    /// let base_only = op.with_inverse(false);  // == without negation
    /// let negated = op.with_inverse(true);    // != with negation
    /// ```
    pub fn with_inverse(&self, inverse: bool) -> Self {
        Self {
            base: self.base.clone(),
            inverse,
        }
    }
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Exhaustive on purpose: a new `BaseOperator` variant must be handled
        // here at compile time rather than panicking in a catch-all arm.
        let prefix = if self.inverse { "NOT " } else { "" };
        match &self.base {
            BaseOperator::Eq if !self.inverse => write!(f, "=="),
            BaseOperator::Eq => write!(f, "!="),
            BaseOperator::Comparison(ComparisonOrdering::Greater) if !self.inverse => {
                write!(f, ">")
            }
            BaseOperator::Comparison(ComparisonOrdering::Greater) => write!(f, "<="),
            BaseOperator::Comparison(ComparisonOrdering::Less) if !self.inverse => write!(f, "<"),
            BaseOperator::Comparison(ComparisonOrdering::Less) => write!(f, ">="),
            BaseOperator::Custom(name) => {
                if self.inverse {
                    write!(f, "NOT {}", name)
                } else {
                    write!(f, "{}", name)
                }
            }
            BaseOperator::Contains => write!(f, "{}CONTAINS", prefix),
            BaseOperator::StartsWith => write!(f, "{}STARTS WITH", prefix),
            BaseOperator::EndsWith => write!(f, "{}ENDS WITH", prefix),
            BaseOperator::AllOf => write!(f, "{}ALL OF", prefix),
            BaseOperator::AnyOf => write!(f, "{}IN", prefix),
            BaseOperator::Between => write!(f, "{}BETWEEN", prefix),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_op_implements_eq_and_hash() {
        // `Eq`: equal operators compare equal, distinct ones do not.
        assert_eq!(Op::EQ, Op::EQ);
        assert_ne!(Op::EQ, Op::NE);
        assert_eq!(Op::GT, Op::GT);
        assert_ne!(Op::GT, Op::GTE);

        // `Hash` + `Eq`: equal ops dedupe in a `HashSet`, distinct ones don't.
        let mut set = HashSet::new();
        set.insert(Op::EQ);
        set.insert(Op::NE);
        set.insert(Op::EQ); // duplicate — must dedupe, not add a second entry
        assert_eq!(set.len(), 2);
        assert!(set.contains(&Op::EQ));
        assert!(set.contains(&Op::NE));
        assert!(!set.contains(&Op::GT));
    }

    #[test]
    fn test_comparison_operators() {
        use crate::DnfField;

        let test_cases: Vec<(Op, Value, Value, bool, &str)> = vec![
            // ===== Equality =====
            (
                Op::EQ,
                Value::Int(42),
                Value::Int(42),
                true,
                "eq: equal values",
            ),
            (
                Op::EQ,
                Value::Int(42),
                Value::Int(43),
                false,
                "eq: different values",
            ),
            (
                Op::NE,
                Value::Int(42),
                Value::Int(43),
                true,
                "ne: different values",
            ),
            (
                Op::NE,
                Value::Int(42),
                Value::Int(42),
                false,
                "ne: equal values",
            ),
            // ===== Greater Than =====
            (Op::GT, Value::Int(10), Value::Int(5), true, "gt: greater"),
            (Op::GT, Value::Int(5), Value::Int(10), false, "gt: less"),
            (Op::GT, Value::Int(5), Value::Int(5), false, "gt: equal"),
            // ===== Less Than =====
            (Op::LT, Value::Int(5), Value::Int(10), true, "lt: less"),
            (Op::LT, Value::Int(10), Value::Int(5), false, "lt: greater"),
            (Op::LT, Value::Int(5), Value::Int(5), false, "lt: equal"),
            // ===== Greater Than or Equal =====
            (Op::GTE, Value::Int(10), Value::Int(5), true, "gte: greater"),
            (Op::GTE, Value::Int(5), Value::Int(5), true, "gte: equal"),
            (Op::GTE, Value::Int(5), Value::Int(10), false, "gte: less"),
            // ===== Less Than or Equal =====
            (Op::LTE, Value::Int(5), Value::Int(10), true, "lte: less"),
            (Op::LTE, Value::Int(5), Value::Int(5), true, "lte: equal"),
            (
                Op::LTE,
                Value::Int(10),
                Value::Int(5),
                false,
                "lte: greater",
            ),
        ];

        for (op, left, right, expected, desc) in test_cases {
            assert_eq!(left.evaluate(&op, &right), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_string_operators() {
        use crate::DnfField;

        let test_cases: Vec<(Op, Value, Value, bool, &str)> = vec![
            // ===== CONTAINS =====
            (
                Op::CONTAINS,
                Value::from("hello world"),
                Value::from("world"),
                true,
                "contains: found",
            ),
            (
                Op::CONTAINS,
                Value::from("hello world"),
                Value::from("xyz"),
                false,
                "contains: not found",
            ),
            (
                Op::NOT_CONTAINS,
                Value::from("hello world"),
                Value::from("xyz"),
                true,
                "not_contains: missing",
            ),
            (
                Op::NOT_CONTAINS,
                Value::from("hello world"),
                Value::from("world"),
                false,
                "not_contains: found",
            ),
            // ===== STARTS WITH =====
            (
                Op::STARTS_WITH,
                Value::from("hello"),
                Value::from("hel"),
                true,
                "starts_with: match",
            ),
            (
                Op::STARTS_WITH,
                Value::from("hello"),
                Value::from("bye"),
                false,
                "starts_with: no match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::from("hello"),
                Value::from("bye"),
                true,
                "not_starts_with: no match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::from("hello"),
                Value::from("hel"),
                false,
                "not_starts_with: match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::from("hello"),
                Value::from("hello"),
                false,
                "not_starts_with: exact match",
            ),
            // ===== ENDS WITH =====
            (
                Op::ENDS_WITH,
                Value::from("hello"),
                Value::from("llo"),
                true,
                "ends_with: match",
            ),
            (
                Op::ENDS_WITH,
                Value::from("hello"),
                Value::from("xyz"),
                false,
                "ends_with: no match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from("hello"),
                Value::from("xyz"),
                true,
                "not_ends_with: no match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from("hello"),
                Value::from("llo"),
                false,
                "not_ends_with: match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from("hello"),
                Value::from("hello"),
                false,
                "not_ends_with: exact match",
            ),
            // ===== Numeric string conversion =====
            (
                Op::NOT_STARTS_WITH,
                Value::Int(142),
                Value::Int(99),
                true,
                "numeric not_starts_with: no match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::Int(142),
                Value::Int(14),
                false,
                "numeric not_starts_with: match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::Float(3.04),
                Value::from("2"),
                true,
                "float not_starts_with: no match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::Int(142),
                Value::Int(99),
                true,
                "numeric not_ends_with: no match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::Int(142),
                Value::Int(42),
                false,
                "numeric not_ends_with: match",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::Float(3.00),
                Value::from("5"),
                true,
                "float not_ends_with: no match",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::from("hello"),
                Value::from(""),
                false,
                "not_starts_with: everything starts with empty",
            ),
            (
                Op::NOT_STARTS_WITH,
                Value::from(""),
                Value::from("x"),
                true,
                "not_starts_with: empty doesn't start with x",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from("hello"),
                Value::from(""),
                false,
                "not_ends_with: everything ends with empty",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from(""),
                Value::from("x"),
                true,
                "not_ends_with: empty doesn't end with x",
            ),
        ];

        for (op, left, right, expected, desc) in test_cases {
            assert_eq!(left.evaluate(&op, &right), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_between_operators() {
        use crate::DnfField;

        let int_range = |min: i64, max: i64| Value::from(vec![min, max]);
        let uint_range = |min: u64, max: u64| Value::from(vec![min, max]);
        let float_range = |min: f64, max: f64| Value::from(vec![min, max]);

        let test_cases: Vec<(Op, Value, Value, bool, &str)> = vec![
            // ===== Integer BETWEEN =====
            (
                Op::BETWEEN,
                Value::Int(50),
                int_range(10, 100),
                true,
                "i64: middle of range",
            ),
            (
                Op::BETWEEN,
                Value::Int(10),
                int_range(10, 100),
                true,
                "i64: at min (inclusive)",
            ),
            (
                Op::BETWEEN,
                Value::Int(100),
                int_range(10, 100),
                true,
                "i64: at max (inclusive)",
            ),
            (
                Op::BETWEEN,
                Value::Int(5),
                int_range(10, 100),
                false,
                "i64: below min",
            ),
            (
                Op::BETWEEN,
                Value::Int(101),
                int_range(10, 100),
                false,
                "i64: above max",
            ),
            // ===== Unsigned Integer BETWEEN =====
            (
                Op::BETWEEN,
                Value::Uint(50),
                uint_range(10, 100),
                true,
                "u64: middle of range",
            ),
            (
                Op::BETWEEN,
                Value::Uint(10),
                uint_range(10, 100),
                true,
                "u64: at min",
            ),
            (
                Op::BETWEEN,
                Value::Uint(100),
                uint_range(10, 100),
                true,
                "u64: at max",
            ),
            (
                Op::BETWEEN,
                Value::Uint(5),
                uint_range(10, 100),
                false,
                "u64: below min",
            ),
            (
                Op::BETWEEN,
                Value::Uint(101),
                uint_range(10, 100),
                false,
                "u64: above max",
            ),
            // ===== Float BETWEEN =====
            (
                Op::BETWEEN,
                Value::Float(50.5),
                float_range(10.0, 100.0),
                true,
                "f64: middle of range",
            ),
            (
                Op::BETWEEN,
                Value::Float(10.0),
                float_range(10.0, 100.0),
                true,
                "f64: at min",
            ),
            (
                Op::BETWEEN,
                Value::Float(100.0),
                float_range(10.0, 100.0),
                true,
                "f64: at max",
            ),
            (
                Op::BETWEEN,
                Value::Float(9.99),
                float_range(10.0, 100.0),
                false,
                "f64: below min",
            ),
            (
                Op::BETWEEN,
                Value::Float(100.01),
                float_range(10.0, 100.0),
                false,
                "f64: above max",
            ),
            // ===== NOT BETWEEN =====
            (
                Op::NOT_BETWEEN,
                Value::Int(50),
                int_range(10, 100),
                false,
                "NOT BETWEEN: inside range",
            ),
            (
                Op::NOT_BETWEEN,
                Value::Int(5),
                int_range(10, 100),
                true,
                "NOT BETWEEN: below min",
            ),
            (
                Op::NOT_BETWEEN,
                Value::Int(101),
                int_range(10, 100),
                true,
                "NOT BETWEEN: above max",
            ),
            (
                Op::NOT_BETWEEN,
                Value::Float(50.5),
                float_range(10.0, 100.0),
                false,
                "NOT BETWEEN f64: inside",
            ),
            (
                Op::NOT_BETWEEN,
                Value::Float(9.99),
                float_range(10.0, 100.0),
                true,
                "NOT BETWEEN f64: outside",
            ),
            // ===== Cross-type =====
            (
                Op::BETWEEN,
                Value::Int(50),
                float_range(10.5, 100.5),
                true,
                "i64 with FloatArray range",
            ),
            (
                Op::BETWEEN,
                Value::Float(50.5),
                int_range(10, 100),
                true,
                "f64 with IntArray range",
            ),
            (
                Op::BETWEEN,
                Value::Uint(50),
                int_range(10, 100),
                true,
                "u64 with IntArray range",
            ),
            // ===== Single value range =====
            (
                Op::BETWEEN,
                Value::Int(50),
                int_range(50, 50),
                true,
                "single value range: exact match",
            ),
            (
                Op::BETWEEN,
                Value::Int(49),
                int_range(50, 50),
                false,
                "single value range: below",
            ),
            (
                Op::BETWEEN,
                Value::Int(51),
                int_range(50, 50),
                false,
                "single value range: above",
            ),
            // ===== Negative ranges =====
            (
                Op::BETWEEN,
                Value::Int(-50),
                int_range(-100, -10),
                true,
                "negative range: inside",
            ),
            (
                Op::BETWEEN,
                Value::Int(-5),
                int_range(-100, -10),
                false,
                "negative range: above max",
            ),
            (
                Op::BETWEEN,
                Value::Int(-101),
                int_range(-100, -10),
                false,
                "negative range: below min",
            ),
            // ===== Range crossing zero =====
            (
                Op::BETWEEN,
                Value::Int(0),
                int_range(-10, 10),
                true,
                "zero-crossing: at zero",
            ),
            (
                Op::BETWEEN,
                Value::Int(-5),
                int_range(-10, 10),
                true,
                "zero-crossing: negative",
            ),
            (
                Op::BETWEEN,
                Value::Int(5),
                int_range(-10, 10),
                true,
                "zero-crossing: positive",
            ),
            // ===== Invalid range values =====
            (
                Op::BETWEEN,
                Value::Int(50),
                Value::Int(100),
                false,
                "invalid: scalar instead of array",
            ),
            (
                Op::BETWEEN,
                Value::Int(50),
                Value::from("10,100"),
                false,
                "invalid: string",
            ),
            (
                Op::BETWEEN,
                Value::Int(50),
                Value::from(vec![10i64]),
                false,
                "invalid: array with 1 element",
            ),
            // ===== Unsupported field types =====
            (
                Op::BETWEEN,
                Value::from("hello"),
                int_range(10, 100),
                false,
                "string field: not supported",
            ),
            (
                Op::BETWEEN,
                Value::Bool(true),
                int_range(0, 1),
                false,
                "bool field: not supported",
            ),
            // ===== Boundary values =====
            (
                Op::BETWEEN,
                Value::Int(0),
                int_range(i64::MIN, i64::MAX),
                true,
                "i64 extremes: zero",
            ),
            (
                Op::BETWEEN,
                Value::Int(i64::MIN),
                int_range(i64::MIN, i64::MAX),
                true,
                "i64 extremes: MIN",
            ),
            (
                Op::BETWEEN,
                Value::Int(i64::MAX),
                int_range(i64::MIN, i64::MAX),
                true,
                "i64 extremes: MAX",
            ),
            (
                Op::BETWEEN,
                Value::Uint(0),
                uint_range(0, u64::MAX),
                true,
                "u64 extremes: zero",
            ),
            (
                Op::BETWEEN,
                Value::Uint(u64::MAX),
                uint_range(0, u64::MAX),
                true,
                "u64 extremes: MAX",
            ),
        ];

        for (op, field, range, expected, desc) in test_cases {
            assert_eq!(field.evaluate(&op, &range), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_all_of_operators() {
        // Test data: reusable field arrays
        let field_int: [i64; 5] = [1, 2, 3, 4, 5];
        let field_uint: [u64; 3] = [10, 20, 30];
        let field_str: [String; 3] = [
            "apple".to_string(),
            "banana".to_string(),
            "cherry".to_string(),
        ];
        let field_bool: [bool; 2] = [true, false];
        let empty_field: [i64; 0] = [];

        // Helper to create HashSets
        let int_set = |vals: &[i64]| -> HashSet<i64> { vals.iter().copied().collect() };
        let str_set =
            |vals: &[&str]| -> HashSet<String> { vals.iter().map(|s| s.to_string()).collect() };

        // (operator, field_slice, query_value, expected, description)
        type TestCase<'a, T> = (Op, &'a [T], Value, bool, &'static str);

        // Integer tests
        let int_tests: Vec<TestCase<i64>> = vec![
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2, 3]),
                true,
                "subset present",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2, 6]),
                false,
                "missing element",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![0i64; 0]),
                true,
                "empty subset (vacuously true)",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2u64, 3]),
                true,
                "cross-type int/uint",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2, 3, 2, 3]),
                true,
                "duplicates ignored",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(int_set(&[2, 3])),
                true,
                "IntSet: contains all",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(int_set(&[2, 6])),
                false,
                "IntSet: missing 6",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(int_set(&[])),
                true,
                "IntSet: empty (vacuously true)",
            ),
            (
                Op::NOT_ALL_OF,
                &field_int,
                Value::from(vec![2, 3]),
                false,
                "NOT ALL OF: subset present",
            ),
            (
                Op::NOT_ALL_OF,
                &field_int,
                Value::from(vec![2, 6]),
                true,
                "NOT ALL OF: missing element",
            ),
            (
                Op::ALL_OF,
                &empty_field,
                Value::from(vec![1, 2, 3]),
                false,
                "empty field: returns false",
            ),
            (
                Op::ALL_OF,
                &empty_field,
                Value::from(int_set(&[])),
                true,
                "empty field + empty set: true",
            ),
        ];

        for (op, field, query, expected, desc) in int_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Uint tests
        let uint_tests: Vec<TestCase<u64>> = vec![(
            Op::ALL_OF,
            &field_uint,
            Value::from(vec![10u64, 20, 10]),
            true,
            "duplicates ignored",
        )];

        for (op, field, query, expected, desc) in uint_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // String tests
        let str_tests: Vec<TestCase<String>> = vec![
            (
                Op::ALL_OF,
                &field_str,
                Value::from(vec!["banana", "cherry"]),
                true,
                "string subset present",
            ),
            (
                Op::ALL_OF,
                &field_str,
                Value::from(vec!["banana", "grape"]),
                false,
                "string missing element",
            ),
            (
                Op::ALL_OF,
                &field_str,
                Value::from(str_set(&["apple", "cherry"])),
                true,
                "StringSet: contains all",
            ),
            (
                Op::ALL_OF,
                &field_str,
                Value::from(str_set(&["apple", "grape"])),
                false,
                "StringSet: missing grape",
            ),
        ];

        for (op, field, query, expected, desc) in str_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Bool tests
        let bool_tests: Vec<TestCase<bool>> = vec![
            (
                Op::ALL_OF,
                &field_bool,
                Value::from(vec![true, true, true]),
                true,
                "bool: multiple true = single true",
            ),
            (
                Op::ALL_OF,
                &field_bool,
                Value::from(vec![true, false, true, false]),
                true,
                "bool: duplicates of both",
            ),
            (
                Op::ALL_OF,
                &[true, true, true],
                Value::from(vec![true, false]),
                false,
                "bool: all true missing false",
            ),
        ];

        for (op, field, query, expected, desc) in bool_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Float tests: `FloatArray` arms were previously missing from `iter_all_of`,
        // so a `Vec<f64>` field always fell through to `item == query_value` (always
        // false). See issue #7.
        let field_float: [f64; 2] = [1.5, 2.5];
        let empty_field_float: [f64; 0] = [];
        let float_tests: Vec<TestCase<f64>> = vec![
            (
                Op::ALL_OF,
                &field_float,
                Value::from(vec![1.5_f64, 2.5]),
                true,
                "FloatArray: all present",
            ),
            (
                Op::ALL_OF,
                &field_float,
                Value::from(vec![1.5_f64]),
                true,
                "FloatArray: subset (ALL OF [1.5])",
            ),
            (
                Op::ALL_OF,
                &field_float,
                Value::from(vec![1.0_f64, 2.5]),
                false,
                "FloatArray: missing 1.0",
            ),
            (
                Op::NOT_ALL_OF,
                &field_float,
                Value::from(vec![1.5_f64, 2.5]),
                false,
                "NOT ALL OF: all present",
            ),
            (
                Op::NOT_ALL_OF,
                &field_float,
                Value::from(vec![1.0_f64, 2.5]),
                true,
                "NOT ALL OF: missing element",
            ),
            (
                Op::ALL_OF,
                &empty_field_float,
                Value::from(Vec::<f64>::new()),
                true,
                "empty field + empty FloatArray: vacuously true",
            ),
            (
                Op::ALL_OF,
                &empty_field_float,
                Value::from(vec![1.5_f64]),
                false,
                "empty field: missing required",
            ),
        ];

        for (op, field, query, expected, desc) in float_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Cross type (the "vice versa" of a float field): an integer field matched
        // against a `FloatArray` query, compared through `PartialEq<Value>`.
        let cross_type_all: Vec<TestCase<i64>> = vec![
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2.0_f64, 3.0]),
                true,
                "cross-type: i64 field matches FloatArray",
            ),
            (
                Op::ALL_OF,
                &field_int,
                Value::from(vec![2.0_f64, 6.0]),
                false,
                "cross-type: i64 field missing 6.0",
            ),
        ];

        for (op, field, query, expected, desc) in cross_type_all {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        let cross_type_uint_all: Vec<TestCase<u64>> = vec![
            (
                Op::ALL_OF,
                &field_uint,
                Value::from(vec![20.0_f64, 30.0]),
                true,
                "cross-type: u64 field matches FloatArray",
            ),
            (
                Op::ALL_OF,
                &field_uint,
                Value::from(vec![20.0_f64, 40.0]),
                false,
                "cross-type: u64 field missing 40.0",
            ),
        ];

        for (op, field, query, expected, desc) in cross_type_uint_all {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Large sets (>64 elements)
        let large_field: Vec<i64> = (1..=100).collect();
        let large_tests = vec![
            (
                Value::from((1..=70).collect::<Vec<i64>>()),
                true,
                "70 required elements",
            ),
            (
                Value::from((1..=100).collect::<Vec<i64>>()),
                true,
                "100 required elements",
            ),
            (
                Value::from((2..=101).collect::<Vec<i64>>()),
                false,
                "missing element 101",
            ),
        ];

        for (query, expected, desc) in large_tests {
            assert_eq!(
                Op::ALL_OF.any(large_field.iter(), &query),
                expected,
                "Failed: {}",
                desc
            );
        }
    }

    #[test]
    fn test_any_of_operators() {
        // Test data: reusable field arrays
        let field_int: [i64; 5] = [1, 2, 3, 4, 5];
        let field_uint: [u64; 3] = [3, 5, 7];
        let field_str: [String; 3] = ["foo".to_string(), "bar".to_string(), "baz".to_string()];
        let field_bool: [bool; 2] = [true, false];
        let empty_field: [i64; 0] = [];

        // Helper to create HashSets
        let int_set = |vals: &[i64]| -> HashSet<i64> { vals.iter().copied().collect() };
        let uint_set = |vals: &[u64]| -> HashSet<u64> { vals.iter().copied().collect() };
        let str_set =
            |vals: &[&str]| -> HashSet<String> { vals.iter().map(|s| s.to_string()).collect() };
        let bool_set = |vals: &[bool]| -> HashSet<bool> { vals.iter().copied().collect() };

        // (operator, field_slice, query_value, expected, description)
        type TestCase<'a, T> = (Op, &'a [T], Value, bool, &'static str);

        // Integer tests
        let int_tests: Vec<TestCase<i64>> = vec![
            (
                Op::ANY_OF,
                &field_int,
                Value::from(vec![3, 6, 9]),
                true,
                "array contains one",
            ),
            (
                Op::ANY_OF,
                &field_int,
                Value::from(vec![6, 7, 8]),
                false,
                "array contains none",
            ),
            (
                Op::NOT_ANY_OF,
                &field_int,
                Value::from(vec![3, 6, 9]),
                false,
                "NOT ANY OF: contains one",
            ),
            (
                Op::NOT_ANY_OF,
                &field_int,
                Value::from(vec![6, 7, 8]),
                true,
                "NOT ANY OF: contains none",
            ),
            (
                Op::ANY_OF,
                &field_int,
                Value::from(int_set(&[3, 6, 9])),
                true,
                "IntSet: contains 3",
            ),
            (
                Op::ANY_OF,
                &field_int,
                Value::from(int_set(&[6, 7, 8])),
                false,
                "IntSet: contains none",
            ),
            (
                Op::ANY_OF,
                &field_int,
                Value::from(int_set(&[])),
                false,
                "IntSet: empty set returns false",
            ),
            (
                Op::ANY_OF,
                &empty_field,
                Value::from(vec![1, 2, 3]),
                false,
                "empty field returns false",
            ),
            (
                Op::NOT_ANY_OF,
                &empty_field,
                Value::from(vec![1, 2, 3]),
                true,
                "NOT ANY OF: empty field returns true",
            ),
        ];

        for (op, field, query, expected, desc) in int_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Uint tests
        let uint_tests: Vec<TestCase<u64>> = vec![
            (
                Op::ANY_OF,
                &field_uint,
                Value::from(vec![5i64, 9]),
                true,
                "cross-type uint/int contains one",
            ),
            (
                Op::ANY_OF,
                &field_uint,
                Value::from(uint_set(&[20, 40])),
                false,
                "UintSet: contains none",
            ),
        ];

        for (op, field, query, expected, desc) in uint_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // String tests
        let str_tests: Vec<TestCase<String>> = vec![
            (
                Op::ANY_OF,
                &field_str,
                Value::from(vec!["foo", "qux"]),
                true,
                "string array contains one",
            ),
            (
                Op::ANY_OF,
                &field_str,
                Value::from(vec!["qux", "xyz"]),
                false,
                "string array contains none",
            ),
            (
                Op::ANY_OF,
                &field_str,
                Value::from(str_set(&["bar", "grape"])),
                true,
                "StringSet: contains bar",
            ),
            (
                Op::ANY_OF,
                &field_str,
                Value::from(str_set(&["grape", "melon"])),
                false,
                "StringSet: contains none",
            ),
        ];

        for (op, field, query, expected, desc) in str_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Bool tests
        let bool_tests: Vec<TestCase<bool>> = vec![
            (
                Op::ANY_OF,
                &field_bool,
                Value::from(bool_set(&[true])),
                true,
                "BoolSet: contains true",
            ),
            (
                Op::ANY_OF,
                &[true, true, true],
                Value::from(bool_set(&[false])),
                false,
                "all true doesn't contain false",
            ),
            (
                Op::ANY_OF,
                &[true, false, true],
                Value::from(bool_set(&[true, false])),
                true,
                "mixed contains both",
            ),
        ];

        for (op, field, query, expected, desc) in bool_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Float tests: `FloatArray` arms were previously missing from `iter_any_of`,
        // so a `Vec<f64>` field always fell through to `item == query_value` (always
        // false). See issue #7.
        let field_float: [f64; 2] = [1.5, 2.5];
        let empty_field_float: [f64; 0] = [];
        let float_tests: Vec<TestCase<f64>> = vec![
            (
                Op::ANY_OF,
                &field_float,
                Value::from(vec![1.5_f64, 2.5]),
                true,
                "FloatArray: contains 1.5 or 2.5",
            ),
            (
                Op::ANY_OF,
                &field_float,
                Value::from(vec![1.0_f64, 2.5]),
                true,
                "FloatArray: mixed int/float parse (IN [1, 2.5])",
            ),
            (
                Op::ANY_OF,
                &field_float,
                Value::from(vec![9.5_f64, 10.0]),
                false,
                "FloatArray: contains none",
            ),
            (
                Op::NOT_ANY_OF,
                &field_float,
                Value::from(vec![1.5_f64, 2.5]),
                false,
                "NOT ANY OF: contains one",
            ),
            (
                Op::NOT_ANY_OF,
                &field_float,
                Value::from(vec![9.5_f64, 10.0]),
                true,
                "NOT ANY OF: contains none (NOT IN)",
            ),
            (
                Op::ANY_OF,
                &empty_field_float,
                Value::from(vec![1.5_f64, 2.5]),
                false,
                "empty field returns false",
            ),
        ];

        for (op, field, query, expected, desc) in float_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }

        // Edge cases
        let large_field: Vec<i64> = (1..=100).collect();
        let edge_tests = vec![
            (
                Op::ANY_OF,
                Value::from(int_set(&(50..=150).collect::<Vec<_>>())),
                true,
                "large set: overlap",
            ),
            (
                Op::ANY_OF,
                Value::from(int_set(&(200..=300).collect::<Vec<_>>())),
                false,
                "large set: no overlap",
            ),
        ];

        for (op, query, expected, desc) in edge_tests {
            assert_eq!(
                op.any(large_field.iter(), &query),
                expected,
                "Failed: {}",
                desc
            );
        }

        // Boundary values
        let field_extremes: [i64; 5] = [i64::MIN, -1, 0, 1, i64::MAX];
        assert!(
            Op::ANY_OF.any(
                field_extremes.iter(),
                &Value::from(int_set(&[i64::MIN, i64::MAX]))
            ),
            "boundary: i64 extremes"
        );
    }

    #[test]
    fn test_string_membership_fast_path_and_fallback() {
        // String field items take the borrowed `&str` fast path; numeric items
        // fall back to `PartialEq<Value>`. Both must keep the same semantics for
        // array and set operands, with and without inversion.
        let strings = ["rust", "go", "dnf"];
        let ints = [1i64, 42, 7];
        let array = Value::from(vec!["rust", "42", "java"]);
        let set = Value::string_set(["rust", "42", "java"]);

        let cases: Vec<(bool, bool, &str)> = vec![
            (
                Op::ANY_OF.any(strings.iter(), &array),
                true,
                "array: string hit",
            ),
            (
                Op::ANY_OF.any(strings.iter(), &set),
                true,
                "set: string hit",
            ),
            (
                Op::ALL_OF.any(strings.iter(), &Value::from(vec!["rust", "go"])),
                true,
                "array: all strings present",
            ),
            (
                Op::ALL_OF.any(strings.iter(), &Value::string_set(["rust", "go"])),
                true,
                "set: all strings present",
            ),
            (
                Op::ANY_OF.any(ints.iter(), &array),
                true,
                "array: numeric cross-type hit",
            ),
            (
                Op::ANY_OF.any(ints.iter(), &set),
                true,
                "set: numeric cross-type hit",
            ),
            (
                Op::ALL_OF.any(ints.iter(), &Value::from(vec!["1", "42"])),
                true,
                "array: numeric cross-type all",
            ),
            (
                Op::NOT_ANY_OF.any(strings.iter(), &Value::from(vec!["java", "python"])),
                true,
                "array: inverted miss",
            ),
        ];

        for (actual, expected, desc) in cases {
            assert_eq!(actual, expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_operator_display() {
        let test_cases: Vec<(Op, &str)> = vec![
            (Op::EQ, "=="),
            (Op::NE, "!="),
            (Op::GT, ">"),
            (Op::LT, "<"),
            (Op::GTE, ">="),
            (Op::LTE, "<="),
            (Op::CONTAINS, "CONTAINS"),
            (Op::NOT_CONTAINS, "NOT CONTAINS"),
            (Op::STARTS_WITH, "STARTS WITH"),
            (Op::ENDS_WITH, "ENDS WITH"),
            (Op::NOT_STARTS_WITH, "NOT STARTS WITH"),
            (Op::NOT_ENDS_WITH, "NOT ENDS WITH"),
            (Op::ALL_OF, "ALL OF"),
            (Op::NOT_ALL_OF, "NOT ALL OF"),
            (Op::ANY_OF, "IN"),
            (Op::NOT_ANY_OF, "NOT IN"),
            (Op::BETWEEN, "BETWEEN"),
            (Op::NOT_BETWEEN, "NOT BETWEEN"),
        ];

        for (op, expected) in test_cases {
            assert_eq!(op.to_string(), expected, "Failed: {} != {}", op, expected);
        }
    }

    #[test]
    fn test_scalar_float() {
        let nan = f64::NAN;
        // (field, op, operand, expected, desc)
        let cases: Vec<(f64, Op, Value, bool, &str)> = vec![
            // NaN field never matches any comparison (SQL semantics).
            (
                nan,
                Op::LTE,
                Value::Float(5.0),
                false,
                "NaN field <= 5.0 is false",
            ),
            (
                nan,
                Op::GTE,
                Value::Float(5.0),
                false,
                "NaN field >= 5.0 is false",
            ),
            (
                nan,
                Op::EQ,
                Value::Float(5.0),
                false,
                "NaN field == 5.0 is false",
            ),
            (
                nan,
                Op::GT,
                Value::Float(5.0),
                false,
                "NaN field > 5.0 is false",
            ),
            (
                nan,
                Op::LT,
                Value::Float(5.0),
                false,
                "NaN field < 5.0 is false",
            ),
            // A NaN operand never matches either.
            (
                nan,
                Op::EQ,
                Value::Float(f64::NAN),
                false,
                "NaN field == NaN value is false",
            ),
            (
                5.0,
                Op::EQ,
                Value::Float(f64::NAN),
                false,
                "5.0 field == NaN value is false",
            ),
            // Regular float comparisons still work.
            (5.0, Op::EQ, Value::Float(5.0), true, "5.0 == 5.0 is true"),
            (3.0, Op::LT, Value::Float(5.0), true, "3.0 < 5.0 is true"),
            (5.0, Op::GT, Value::Float(3.0), true, "5.0 > 3.0 is true"),
            (5.0, Op::LTE, Value::Float(5.0), true, "5.0 <= 5.0 is true"),
            (5.0, Op::GTE, Value::Float(5.0), true, "5.0 >= 5.0 is true"),
        ];

        for (field, op, operand, expected, desc) in cases {
            assert_eq!(op.scalar_float(field, &operand), expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_scalar_f32_compares_in_f32_precision() {
        // Regression for E5: an `f32` field must compare in `f32` precision so
        // it matches an operand regardless of whether it arrived as an `f32`
        // literal (builder) or an `f64` parsed from a decimal string (parser).
        //
        // The two 0.1 operands below are *different* `f64` bit patterns:
        //   parser:  Value::Float(0.1_f64)          == 0.1000000000000000055…
        //   builder: Value::Float(0.1_f32 as f64)   == 0.1000000014901161…
        // Widening the field to `f64` (the old behavior) made `0.1_f32 == 0.1`
        // false; narrowing the operand to `f32` makes both match.
        let parser_01 = Value::Float(0.1_f64);
        let builder_01 = Value::Float(0.1_f32 as f64);
        let parser_pi = Value::Float(2.71_f64);

        // (field, op, operand, expected, desc)
        let cases: Vec<(f32, Op, Value, bool, &str)> = vec![
            // --- E5 core: equality across both construction paths ---
            (
                0.1,
                Op::EQ,
                parser_01.clone(),
                true,
                "0.1_f32 == parser 0.1 (f64)",
            ),
            (
                0.1,
                Op::EQ,
                builder_01.clone(),
                true,
                "0.1_f32 == builder 0.1_f32",
            ),
            (
                0.1,
                Op::NE,
                parser_01.clone(),
                false,
                "0.1_f32 != parser 0.1 is false",
            ),
            (
                2.71,
                Op::EQ,
                parser_pi.clone(),
                true,
                "2.71_f32 == parser 2.71 (f64)",
            ),
            // --- ordering must agree with equality (no Equal-vs-Less split) ---
            (
                0.1,
                Op::GT,
                parser_01.clone(),
                false,
                "0.1_f32 > 0.1 is false",
            ),
            (
                0.1,
                Op::LT,
                parser_01.clone(),
                false,
                "0.1_f32 < 0.1 is false",
            ),
            (
                0.1,
                Op::GTE,
                parser_01.clone(),
                true,
                "0.1_f32 >= 0.1 is true",
            ),
            (
                0.1,
                Op::LTE,
                parser_01.clone(),
                true,
                "0.1_f32 <= 0.1 is true",
            ),
            (
                0.1,
                Op::LT,
                Value::Float(0.2),
                true,
                "0.1_f32 < 0.2 is true",
            ),
            (
                0.2,
                Op::GT,
                parser_01.clone(),
                true,
                "0.2_f32 > 0.1 is true",
            ),
            // --- BETWEEN with inclusive float bounds (E5 reported false) ---
            (
                0.1,
                Op::BETWEEN,
                Value::from(vec![0.0_f64, 0.1]),
                true,
                "0.1_f32 BETWEEN [0.0, 0.1] (upper inclusive)",
            ),
            (
                0.1,
                Op::BETWEEN,
                Value::from(vec![0.1_f64, 1.0]),
                true,
                "0.1_f32 BETWEEN [0.1, 1.0] (lower inclusive)",
            ),
            (
                0.1,
                Op::NOT_BETWEEN,
                Value::from(vec![0.0_f64, 0.1]),
                false,
                "0.1_f32 NOT BETWEEN [0.0, 0.1] is false",
            ),
            (
                0.05,
                Op::BETWEEN,
                Value::from(vec![0.1_f64, 1.0]),
                false,
                "0.05_f32 BETWEEN [0.1, 1.0] is false",
            ),
            // BETWEEN over integer bounds (bounds narrowed to f32).
            (
                3.0,
                Op::BETWEEN,
                Value::from(vec![1i64, 5]),
                true,
                "3.0_f32 BETWEEN int [1, 5]",
            ),
            (
                3.0,
                Op::BETWEEN,
                Value::from(vec![1u64, 5]),
                true,
                "3.0_f32 BETWEEN uint [1, 5]",
            ),
            (
                3.0,
                Op::BETWEEN,
                Value::Int(5),
                false,
                "BETWEEN with a non-array operand is inapplicable (false)",
            ),
            // --- cross-type scalar equality / ordering ---
            (5.0, Op::EQ, Value::Int(5), true, "5.0_f32 == Int(5)"),
            (5.0, Op::EQ, Value::Uint(5), true, "5.0_f32 == Uint(5)"),
            (5.0, Op::GT, Value::Int(3), true, "5.0_f32 > Int(3)"),
            (5.0, Op::LT, Value::Uint(10), true, "5.0_f32 < Uint(10)"),
            (
                5.0,
                Op::EQ,
                Value::String("5".into()),
                true,
                "5.0_f32 == \"5\" via string repr",
            ),
            (
                5.0,
                Op::EQ,
                Value::String("abc".into()),
                false,
                "5.0_f32 == \"abc\" is false",
            ),
            // --- membership (ANY OF / ALL OF) in f32 precision ---
            (
                0.1,
                Op::ANY_OF,
                Value::from(vec![1.0_f64, 0.1, 9.0]),
                true,
                "0.1_f32 ANY OF [1.0, parser 0.1, 9.0]",
            ),
            (
                5.0,
                Op::ANY_OF,
                Value::from(vec![1.0_f64, 2.0]),
                false,
                "5.0_f32 ANY OF [1.0, 2.0] is false",
            ),
            (
                5.0,
                Op::ALL_OF,
                Value::from(vec![5.0_f64]),
                true,
                "5.0_f32 ALL OF [5.0]",
            ),
            // --- string operators on the stringified field ---
            (
                0.1,
                Op::CONTAINS,
                Value::String("0.1".into()),
                true,
                "0.1_f32 CONTAINS \"0.1\"",
            ),
            (
                0.5,
                Op::STARTS_WITH,
                Value::String("0.".into()),
                true,
                "0.5_f32 STARTS WITH \"0.\"",
            ),
            (
                1.5,
                Op::ENDS_WITH,
                Value::String(".5".into()),
                true,
                "1.5_f32 ENDS WITH \".5\"",
            ),
            // --- IEEE / NaN / signed-zero edge cases ---
            (
                f32::NAN,
                Op::EQ,
                Value::Float(5.0),
                false,
                "NaN field == 5.0 is false",
            ),
            (
                f32::NAN,
                Op::LTE,
                Value::Float(5.0),
                false,
                "NaN field <= 5.0 is false",
            ),
            (
                f32::NAN,
                Op::NE,
                Value::Float(5.0),
                true,
                "NaN field != 5.0 is true",
            ),
            (
                5.0,
                Op::EQ,
                Value::Float(f64::NAN),
                false,
                "5.0 field == NaN operand is false",
            ),
            (
                f32::NAN,
                Op::EQ,
                Value::Float(f64::NAN),
                false,
                "NaN == NaN is false",
            ),
            (
                0.0,
                Op::EQ,
                Value::Float(-0.0),
                true,
                "0.0_f32 == -0.0 (IEEE)",
            ),
            (
                f32::INFINITY,
                Op::GT,
                Value::Float(1e30),
                true,
                "+inf field > 1e30 is true",
            ),
            // --- type-mismatched operands yield false ---
            (
                5.0,
                Op::EQ,
                Value::Bool(true),
                false,
                "5.0_f32 == Bool(true) is false",
            ),
            (5.0, Op::EQ, Value::None, false, "5.0_f32 == None is false"),
            (
                5.0,
                Op::GT,
                Value::String("x".into()),
                false,
                "5.0_f32 > \"x\" is false (no ordering)",
            ),
        ];

        for (field, op, operand, expected, desc) in cases {
            assert_eq!(op.scalar_f32(field, &operand), expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_scalar_f32_field_eval_matches_builder_and_parser_operands() {
        use crate::DnfField;

        // End-to-end through `DnfField::evaluate`: the same `f32` field value
        // compares equal to the operand produced by the builder (`From<&f32>`,
        // which widens via `as f64`) and the operand produced by the parser
        // (an exact `f64` decimal). Both must agree.
        let cases: Vec<(f32, &str)> = vec![
            (0.1, "0.1"),
            (2.71, "2.71"),
            (0.3, "0.3"),
            (123.456, "123.456"),
        ];

        for (field, literal) in cases {
            let builder_operand = Value::from(field); // From<f32>: widened via `as f64`
            let parser_operand = Value::Float(literal.parse::<f64>().unwrap());

            assert!(
                field.evaluate(&Op::EQ, &builder_operand),
                "Failed: {field}_f32 == builder operand"
            );
            assert!(
                field.evaluate(&Op::EQ, &parser_operand),
                "Failed: {field}_f32 == parser operand {literal}"
            );
            assert!(
                !field.evaluate(&Op::NE, &parser_operand),
                "Failed: {field}_f32 != parser operand {literal} must be false"
            );
        }
    }

    #[test]
    fn test_collection_field_scalar_eval_returns_false() {
        use crate::DnfField;

        // An array/set-typed field evaluated through the *scalar* `evaluate()`
        // path returns false — collection fields must be evaluated via `any()`.
        let test_cases: Vec<(Op, Value, Value, &str)> = vec![
            (
                Op::ALL_OF,
                Value::from(vec![1i64, 2, 3]),
                Value::from(vec![2i64, 3]),
                "ALL OF on array field",
            ),
            (
                Op::ANY_OF,
                Value::from(vec![1i64, 2, 3]),
                Value::from(vec![3i64]),
                "ANY OF on array field",
            ),
            (
                Op::BETWEEN,
                Value::from(vec![1i64, 2, 3]),
                Value::from(vec![1i64, 5]),
                "BETWEEN on array field",
            ),
        ];

        for (op, field, query, desc) in test_cases {
            assert!(
                !field.evaluate(&op, &query),
                "Failed: {} should return false",
                desc
            );
        }
    }

    #[test]
    fn test_scalar_membership_any_of_all_of() {
        use crate::DnfField;

        // `ANY OF` / `IN` on a scalar field is membership; `ALL OF` holds only
        // when every element equals the field. `NOT` variants invert the result.
        // Covers every scalar type, cross-type numerics, floats (which the
        // collection path omits), empty operands, and non-membership.
        let cases: Vec<(Value, Op, Value, bool, &str)> = vec![
            // ANY OF / IN membership.
            (
                Value::from("active"),
                Op::ANY_OF,
                Value::from(vec!["active", "pending"]),
                true,
                "string member",
            ),
            (
                Value::from("deleted"),
                Op::ANY_OF,
                Value::from(vec!["active", "pending"]),
                false,
                "string non-member",
            ),
            (
                Value::Int(5),
                Op::ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                true,
                "int member",
            ),
            (
                Value::Uint(5),
                Op::ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                true,
                "uint member cross-type (IntArray)",
            ),
            (
                Value::Float(2.5),
                Op::ANY_OF,
                Value::from(vec![1.5f64, 2.5]),
                true,
                "float member (collection path omits FloatArray)",
            ),
            (
                Value::Bool(true),
                Op::ANY_OF,
                Value::from(vec![true, false]),
                true,
                "bool member",
            ),
            (
                Value::Int(5),
                Op::ANY_OF,
                Value::from(Vec::<i64>::new()),
                false,
                "empty operand is never a member",
            ),
            // NOT IN inverts membership (and is true for a non-member).
            (
                Value::Int(5),
                Op::NOT_ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                false,
                "NOT IN member",
            ),
            (
                Value::Int(4),
                Op::NOT_ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                true,
                "NOT IN non-member",
            ),
            // ALL OF: field must equal every element.
            (
                Value::Int(5),
                Op::ALL_OF,
                Value::from(vec![5i64, 5]),
                true,
                "ALL OF all-equal",
            ),
            (
                Value::Int(5),
                Op::ALL_OF,
                Value::from(vec![5i64, 6]),
                false,
                "ALL OF mixed",
            ),
            (
                Value::Int(5),
                Op::ALL_OF,
                Value::from(Vec::<i64>::new()),
                true,
                "ALL OF empty is vacuously true",
            ),
            // String field membership against a `StringSet` operand (the
            // allocation-free scalar string path).
            (
                Value::from("active"),
                Op::ANY_OF,
                Value::string_set(["active", "pending"]),
                true,
                "string member (StringSet)",
            ),
            (
                Value::from("deleted"),
                Op::ANY_OF,
                Value::string_set(["active", "pending"]),
                false,
                "string non-member (StringSet)",
            ),
            (
                Value::from("banned"),
                Op::NOT_ANY_OF,
                Value::from(vec!["banned", "deleted"]),
                false,
                "string NOT IN a listed value",
            ),
            (
                Value::from("alice"),
                Op::NOT_ANY_OF,
                Value::from(vec!["banned", "deleted"]),
                true,
                "string NOT IN an unlisted value",
            ),
            // String `ALL OF`: a scalar holds one value, so it matches only when
            // every element is that same string.
            (
                Value::from("active"),
                Op::ALL_OF,
                Value::from(vec!["active", "active"]),
                true,
                "string ALL OF all-equal (StringArray)",
            ),
            (
                Value::from("active"),
                Op::ALL_OF,
                Value::from(vec!["active", "pending"]),
                false,
                "string ALL OF mixed",
            ),
            (
                Value::from("active"),
                Op::ALL_OF,
                Value::string_set(["active"]),
                true,
                "string ALL OF single-element (StringSet)",
            ),
            (
                Value::from("active"),
                Op::ALL_OF,
                Value::from(Vec::<&str>::new()),
                true,
                "string ALL OF empty is vacuously true",
            ),
            // Cross-type: a string field against a non-string operand still
            // resolves through the generic fallback.
            (
                Value::from("5"),
                Op::ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                true,
                "string field cross-type member (IntArray)",
            ),
            (
                Value::from("9"),
                Op::ANY_OF,
                Value::from(vec![3i64, 5, 7]),
                false,
                "string field cross-type non-member (IntArray)",
            ),
        ];

        for (field, op, query, expected, desc) in cases {
            assert_eq!(field.evaluate(&op, &query), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_str_scalar_membership_compares_borrowed_strings() {
        // `ANY OF` / `ALL OF` on a string scalar field compare the field
        // against each `StringArray` element as a borrowed `&str`, so no
        // throwaway `Value` is allocated. Exercise the scalar entry point
        // directly (rather than via `evaluate`) to lock in exact, byte-wise
        // matching.
        let cafe = "café"; // multi-byte (`é` is 2 bytes) to catch byte/char mixups

        // (field, op, operand, expected, desc)
        let cases: Vec<(&str, Op, Value, bool, &str)> = vec![
            // StringArray: exact membership.
            (
                cafe,
                Op::ANY_OF,
                Value::from(vec!["café", "tea"]),
                true,
                "ANY OF StringArray member",
            ),
            (
                cafe,
                Op::ANY_OF,
                Value::from(vec!["cafe", "tea"]),
                false,
                "ANY OF StringArray non-member",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::from(vec!["café"]),
                true,
                "ALL OF StringArray singleton member",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::from(vec!["café", "tea"]),
                false,
                "ALL OF StringArray not all members",
            ),
            // Empty operand: `ANY OF` is false, `ALL OF` is vacuously true.
            (
                cafe,
                Op::ANY_OF,
                Value::from(Vec::<&str>::new()),
                false,
                "ANY OF empty array is false",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::from(Vec::<&str>::new()),
                true,
                "ALL OF empty array is vacuously true",
            ),
            // StringSet fast path (O(1) `contains`).
            (
                cafe,
                Op::ANY_OF,
                Value::string_set(["café", "tea"]),
                true,
                "ANY OF StringSet member",
            ),
            (
                cafe,
                Op::ANY_OF,
                Value::string_set(["cafe", "tea"]),
                false,
                "ANY OF StringSet non-member",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::string_set(["café"]),
                true,
                "ALL OF StringSet singleton member",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::string_set(["café", "tea"]),
                false,
                "ALL OF StringSet not all members",
            ),
            (
                cafe,
                Op::ALL_OF,
                Value::string_set(Vec::<&str>::new()),
                true,
                "ALL OF empty set is vacuously true",
            ),
            // A non-string operand falls back to the generic membership path
            // (cross-type: the string "5" matches the integer 5).
            (
                "5",
                Op::ANY_OF,
                Value::from(vec![3_i64, 5, 7]),
                true,
                "ANY OF cross-type member (IntArray)",
            ),
            (
                "9",
                Op::ANY_OF,
                Value::from(vec![3_i64, 5, 7]),
                false,
                "ANY OF cross-type non-member (IntArray)",
            ),
        ];

        for (field, op, operand, expected, desc) in cases {
            assert_eq!(op.scalar_str(field, &operand), expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_all_operators_smoke() {
        use crate::DnfField;

        // Quick smoke test for each operator
        let scalar_tests: Vec<(Value, Op, Value, bool, &str)> = vec![
            (Value::Int(5), Op::EQ, Value::Int(5), true, "EQ"),
            (Value::Int(5), Op::NE, Value::Int(3), true, "NE"),
            (Value::Int(5), Op::GT, Value::Int(3), true, "GT"),
            (Value::Int(3), Op::LT, Value::Int(5), true, "LT"),
            (Value::Int(5), Op::GTE, Value::Int(5), true, "GTE"),
            (Value::Int(5), Op::LTE, Value::Int(5), true, "LTE"),
            (
                Value::from("hello"),
                Op::CONTAINS,
                Value::from("ell"),
                true,
                "CONTAINS",
            ),
            (
                Value::from("hello"),
                Op::NOT_CONTAINS,
                Value::from("xyz"),
                true,
                "NOT_CONTAINS",
            ),
            (
                Value::from("hello"),
                Op::STARTS_WITH,
                Value::from("hel"),
                true,
                "STARTS_WITH",
            ),
            (
                Value::from("hello"),
                Op::ENDS_WITH,
                Value::from("llo"),
                true,
                "ENDS_WITH",
            ),
            (
                Value::from("hello"),
                Op::NOT_STARTS_WITH,
                Value::from("bye"),
                true,
                "NOT_STARTS_WITH",
            ),
            (
                Value::from("hello"),
                Op::NOT_ENDS_WITH,
                Value::from("xyz"),
                true,
                "NOT_ENDS_WITH",
            ),
        ];

        for (field, op, query, expected, desc) in scalar_tests {
            assert_eq!(field.evaluate(&op, &query), expected, "Failed: {}", desc);
        }

        // Collection operators with any()
        let field = [1, 2, 3];
        let collection_tests: Vec<(Op, Value, bool, &str)> = vec![
            (Op::ALL_OF, Value::from(vec![2, 3]), true, "ALL_OF"),
            (Op::NOT_ALL_OF, Value::from(vec![2, 5]), true, "NOT_ALL_OF"),
            (Op::ANY_OF, Value::from(vec![2, 7]), true, "ANY_OF"),
            (Op::NOT_ANY_OF, Value::from(vec![4, 5]), true, "NOT_ANY_OF"),
        ];

        for (op, query, expected, desc) in collection_tests {
            assert_eq!(op.any(field.iter(), &query), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_inverse_ordered_ops_false_when_incomparable() {
        let empty: Vec<i64> = vec![];
        let single = [5_i64];
        let cases: Vec<(bool, &str)> = vec![
            (
                Op::GTE.any(empty.iter(), &Value::Int(4)),
                "empty collection >= 4",
            ),
            (
                Op::LTE.any(empty.iter(), &Value::Int(0)),
                "empty collection <= 0",
            ),
            (
                Op::NOT_BETWEEN.any(single.iter(), &Value::from(vec![1_i64, 10])),
                "NOT BETWEEN on collection",
            ),
            (
                Op::GTE.scalar_int(5, &Value::from("abc")),
                "int >= non-numeric string",
            ),
            (Op::LTE.scalar_int(5, &Value::Bool(true)), "int <= bool"),
            (Op::GTE.scalar_uint(5, &Value::Bool(true)), "uint >= bool"),
            (
                Op::LTE.scalar_float(5.0, &Value::Bool(true)),
                "float <= bool",
            ),
            (
                Op::GTE.scalar_float(f64::NAN, &Value::Float(1.0)),
                "NaN >= 1.0",
            ),
            (Op::GTE.scalar_bool(true, &Value::Int(1)), "bool >= int"),
            (
                Op::NOT_BETWEEN.scalar_int(5, &Value::Int(1)),
                "NOT BETWEEN, non-range operand",
            ),
            (
                Op::NOT_BETWEEN.scalar_str("5", &Value::from(vec![1_i64, 10])),
                "NOT BETWEEN on str",
            ),
            (
                Op::NOT_CONTAINS.scalar_bool(true, &Value::from("t")),
                "NOT CONTAINS on bool",
            ),
        ];
        for (actual, desc) in cases {
            assert!(!actual, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_between_empty_range_clamps_and_inverts() {
        // A negative bound clamps against a field's type rather than making the
        // whole range silently unsatisfiable. `0` (the clamped lower bound, and
        // the min of every unsigned type) is the key corner case.
        //
        // (result, expected, description)
        let int_range = Value::from(vec![-5_i64, 10]);
        let empty_range = Value::from(vec![-10_i64, -5]); // no unsigned value fits
        let upper_zero = Value::from(vec![-5_i64, 0]); // collapses to {0}
        let cases: Vec<(bool, bool, &str)> = vec![
            // Negative lower bound clamps to 0; 0 is included.
            (Op::BETWEEN.scalar_uint(0, &int_range), true, "0 in [-5,10]"),
            (
                Op::NOT_BETWEEN.scalar_uint(0, &int_range),
                false,
                "0 not-outside [-5,10]",
            ),
            // Upper bound of exactly 0: only 0 matches.
            (Op::BETWEEN.scalar_uint(0, &upper_zero), true, "0 in [-5,0]"),
            (
                Op::BETWEEN.scalar_uint(1, &upper_zero),
                false,
                "1 not in [-5,0]",
            ),
            // Empty range (negative upper bound) on an unsigned field: BETWEEN is
            // false, and NOT BETWEEN inverts to true — unlike an inapplicable
            // operand, which is false either way.
            (
                Op::BETWEEN.scalar_uint(0, &empty_range),
                false,
                "0 in empty range",
            ),
            (
                Op::NOT_BETWEEN.scalar_uint(0, &empty_range),
                true,
                "0 outside empty range",
            ),
            // A signed field evaluates the identical query the same way: 0 is not
            // in [-10,-5], so NOT BETWEEN is true. (Regression: these diverged.)
            (
                Op::BETWEEN.scalar_int(0, &empty_range),
                false,
                "i64: 0 in [-10,-5]",
            ),
            (
                Op::NOT_BETWEEN.scalar_int(0, &empty_range),
                true,
                "i64: 0 outside [-10,-5]",
            ),
        ];
        for (actual, expected, desc) in cases {
            assert_eq!(actual, expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_between_range_resolution() {
        // F3: a single resolver classifies an operand as `Inapplicable`,
        // `Empty`, or `Bounds` in one pass, distinguishing "not a range" from
        // "a real range that clamps to nothing". Lock in all three outcomes and
        // the per-type conversions `BETWEEN` relies on.

        // Inapplicable: not a numeric array, or fewer than two bounds.
        for value in [
            Value::Int(5),
            Value::None,
            Value::from(vec![1_i64]),
            Value::from(Vec::<i64>::new()),
            Value::from(vec!["a", "b"]),
            Value::from(vec![true, false]),
        ] {
            assert!(matches!(
                Op::between_range_i64(&value),
                BetweenRange::Inapplicable
            ));
            assert!(matches!(
                Op::between_range_u64(&value),
                BetweenRange::Inapplicable
            ));
            assert!(matches!(
                Op::between_range_f64(&value),
                BetweenRange::Inapplicable
            ));
        }

        // Bounds: every numeric array resolves for every field type.
        assert!(matches!(
            Op::between_range_i64(&Value::from(vec![10_i64, 20])),
            BetweenRange::Bounds(10, 20)
        ));
        assert!(matches!(
            Op::between_range_f64(&Value::from(vec![10_i64, 20])),
            BetweenRange::Bounds(min, max) if min == 10.0 && max == 20.0
        ));
        // A negative lower bound clamps to 0 on an unsigned field.
        assert!(matches!(
            Op::between_range_u64(&Value::from(vec![-5_i64, 10])),
            BetweenRange::Bounds(0, 10)
        ));

        // Empty: a well-formed range that leaves nothing for the field type.
        assert!(matches!(
            Op::between_range_u64(&Value::from(vec![-10_i64, -5])),
            BetweenRange::Empty
        ));
        assert!(matches!(
            Op::between_range_u64(&Value::from(vec![-1.0_f64, -0.5])),
            BetweenRange::Empty
        ));
        assert!(matches!(
            Op::between_range_i64(&Value::from(vec![u64::MAX, u64::MAX])),
            BetweenRange::Empty
        ));

        // Precision: i64 bounds stay exact (no f64 round-trip).
        let big = i64::MAX;
        assert!(matches!(
            Op::between_range_i64(&Value::from(vec![big, big])),
            BetweenRange::Bounds(min, max) if min == big && max == big
        ));

        // Behavior: an inapplicable operand is a hard `false` (inversion does
        // not apply), while an empty range inverts.
        let too_short = Value::from(vec![5_i64]);
        assert!(!Op::BETWEEN.scalar_int(5, &too_short));
        assert!(!Op::NOT_BETWEEN.scalar_int(5, &too_short));

        let empty = Value::from(vec![-10_i64, -5]);
        assert!(!Op::BETWEEN.scalar_uint(0, &empty));
        assert!(Op::NOT_BETWEEN.scalar_uint(0, &empty));
    }

    #[test]
    fn test_between_float_bounds_round_and_nan() {
        // E3: float bounds must ceil the lower bound and floor the upper
        // bound when converting to an integer field (a plain `as i64` /
        // `as u64` truncates toward zero, which wrongly matches values just
        // below the min) and NaN bounds must be rejected, not silently
        // treated as 0.
        let int_field = |v: i64| Op::BETWEEN.scalar_int(v, &Value::from(vec![10.7_f64, 100.0]));
        assert!(
            !int_field(10),
            "min 10.7 ceils to 11, so 10 is out of range"
        );
        assert!(int_field(11), "ceil(10.7) = 11 is in range");
        assert!(int_field(100));

        // A range whose ceil/floor leaves no integer in it is Empty.
        let empty_range = Value::from(vec![10.2_f64, 10.5]);
        assert!(!Op::BETWEEN.scalar_int(10, &empty_range));
        assert!(Op::NOT_BETWEEN.scalar_int(10, &empty_range));

        // NaN bounds are inapplicable (hard false, even for NOT BETWEEN).
        let nan_min = Value::from(vec![f64::NAN, 100.0]);
        assert!(
            !Op::BETWEEN.scalar_int(10, &nan_min),
            "NaN min must not match"
        );
        assert!(
            !Op::NOT_BETWEEN.scalar_int(10, &nan_min),
            "NaN min: NOT BETWEEN must stay false"
        );
        let nan_max = Value::from(vec![0.0, f64::NAN]);
        assert!(
            !Op::BETWEEN.scalar_int(10, &nan_max),
            "NaN max must not match"
        );

        // Infinite bounds saturate: a +inf upper bound matches everything
        // above the (finite) min; a +inf lower bound is Empty.
        let inf_max = Value::from(vec![0.0, f64::INFINITY]);
        assert!(Op::BETWEEN.scalar_int(10, &inf_max));
        assert!(!Op::NOT_BETWEEN.scalar_int(10, &inf_max));
        let inf_min = Value::from(vec![f64::INFINITY, f64::INFINITY]);
        assert!(!Op::BETWEEN.scalar_int(10, &inf_min));
        assert!(Op::NOT_BETWEEN.scalar_int(10, &inf_min));

        // Floor the upper bound against a negative max.
        let negative_max = Value::from(vec![-5.5, -0.5]);
        assert!(
            !Op::BETWEEN.scalar_int(0, &negative_max),
            "floor(-0.5) = -1 excludes 0"
        );
        assert!(
            Op::BETWEEN.scalar_int(-1, &negative_max),
            "-1 is within [-5, -1]"
        );

        // A lower bound that leaves no i64 in range is Empty.
        let too_big = Value::from(vec![1.85e19_f64, 1.85e19]);
        assert!(!Op::BETWEEN.scalar_int(i64::MAX, &too_big));
        assert!(Op::NOT_BETWEEN.scalar_int(i64::MAX, &too_big));

        // Unsigned mirror: ceil(5.1) = 6, so 5 is out of range.
        let uint_field = |v: u64| Op::BETWEEN.scalar_uint(v, &Value::from(vec![5.1_f64, 10.7]));
        assert!(!uint_field(5), "ceil(5.1) = 6, so 5 is out of range");
        assert!(uint_field(6));
        assert!(uint_field(10), "floor(10.7) = 10 is in range");

        // A negative lower bound clamps to 0; a range with a negative
        // upper bound is Empty.
        let clamped = Value::from(vec![-1.5, 0.5]);
        assert!(Op::BETWEEN.scalar_uint(0, &clamped));
        let all_negative = Value::from(vec![-1.5, -0.5]);
        assert!(!Op::BETWEEN.scalar_uint(0, &all_negative));
        assert!(Op::NOT_BETWEEN.scalar_uint(0, &all_negative));
    }

    #[test]
    fn test_none_field_string_ops_return_false() {
        // A `None` field (an unresolvable reference) never matches a string
        // operator, for any operand type and for both plain and inverted ops.
        use crate::field::DnfField;

        // (op, operand, desc) — all expected to evaluate to false.
        let cases: Vec<(Op, Value, &str)> = vec![
            (Op::CONTAINS, Value::from("test"), "CONTAINS string"),
            (Op::STARTS_WITH, Value::from("test"), "STARTS_WITH string"),
            (Op::ENDS_WITH, Value::from("test"), "ENDS_WITH string"),
            (Op::NOT_CONTAINS, Value::from("test"), "NOT_CONTAINS string"),
            (
                Op::NOT_STARTS_WITH,
                Value::from("test"),
                "NOT_STARTS_WITH string",
            ),
            (
                Op::NOT_ENDS_WITH,
                Value::from("test"),
                "NOT_ENDS_WITH string",
            ),
            (Op::CONTAINS, Value::from(42i64), "CONTAINS int"),
            (Op::STARTS_WITH, Value::from(42i64), "STARTS_WITH int"),
            (Op::ENDS_WITH, Value::from(42i64), "ENDS_WITH int"),
            (Op::CONTAINS, Value::from(true), "CONTAINS bool"),
            (Op::STARTS_WITH, Value::from(true), "STARTS_WITH bool"),
            (Op::ENDS_WITH, Value::from(true), "ENDS_WITH bool"),
        ];

        for (op, operand, desc) in cases {
            assert!(!Value::None.evaluate(&op, &operand), "Failed: {desc}");
        }
    }

    #[test]
    fn test_string_ops_none_operand() {
        // F2: a `Value::None` *operand* (an unresolvable reference) never
        // matches, because it renders as `""`. The guard is centralized in
        // `Op::str_match`, shared by the string and numeric scalar paths.
        let none = Value::None;
        let none_cases: Vec<(bool, &str)> = [Op::CONTAINS, Op::STARTS_WITH, Op::ENDS_WITH]
            .into_iter()
            .flat_map(|op| {
                [
                    (op.scalar_str("hello", &none), "scalar_str vs None"),
                    (op.scalar_int(12345, &none), "scalar_int vs None"),
                    (op.scalar_uint(12345, &none), "scalar_uint vs None"),
                    (op.scalar_float(12.5, &none), "scalar_float vs None"),
                ]
            })
            .collect();
        for (actual, desc) in none_cases {
            assert!(!actual, "Failed: {desc}");
        }

        // (actual, expected, desc) — inversion, empty-string operand, and
        // normal operands (including numeric stringification).
        let cases: Vec<(bool, bool, &str)> = vec![
            // Inversion still applies to the (false) result, as before.
            (
                Op::NOT_CONTAINS.scalar_str("hello", &none),
                true,
                "NOT_CONTAINS vs None inverts to true",
            ),
            (
                Op::NOT_STARTS_WITH.scalar_int(12345, &none),
                true,
                "NOT_STARTS_WITH vs None inverts to true",
            ),
            // The empty string is a real operand and matches every haystack.
            (
                Op::CONTAINS.scalar_str("hello", &Value::from("")),
                true,
                "CONTAINS empty string",
            ),
            (
                Op::STARTS_WITH.scalar_str("hello", &Value::from("")),
                true,
                "STARTS_WITH empty string",
            ),
            (
                Op::ENDS_WITH.scalar_str("hello", &Value::from("")),
                true,
                "ENDS_WITH empty string",
            ),
            // Normal operands still work, including numeric stringification.
            (
                Op::CONTAINS.scalar_int(12345, &Value::from("234")),
                true,
                "CONTAINS int substring",
            ),
            (
                Op::CONTAINS.scalar_int(12345, &Value::from("999")),
                false,
                "CONTAINS int non-substring",
            ),
            (
                Op::STARTS_WITH.scalar_int(12345, &Value::from("123")),
                true,
                "STARTS_WITH int prefix",
            ),
            (
                Op::ENDS_WITH.scalar_int(12345, &Value::from("345")),
                true,
                "ENDS_WITH int suffix",
            ),
            (
                Op::CONTAINS.scalar_str("hello world", &Value::from("lo wo")),
                true,
                "CONTAINS str substring",
            ),
        ];
        for (actual, expected, desc) in cases {
            assert_eq!(actual, expected, "Failed: {desc}");
        }
    }
}
