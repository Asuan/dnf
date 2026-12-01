use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fmt;

/// Largest integer such that every integer up to it is exactly representable as [`f64`].
pub const MAX_SAFE_INTEGER_FOR_FLOAT: i64 = 1_i64 << f64::MANTISSA_DIGITS;

/// `2^63`, the first power of two above [`i64::MAX`], as an [`f64`].
const TWO_POW_63: f64 = 9_223_372_036_854_775_808.0;
/// `2^64`, the first power of two above [`u64::MAX`], as an [`f64`].
const TWO_POW_64: f64 = 18_446_744_073_709_551_616.0;

/// Generates an exact integer-vs-[`f64`] ordering helper for one integer type.
///
/// Returns [`None`] only for NaN. Compares the full integer rather than widening
/// it to [`f64`], so `2^53 + 1` orders above `Float(2^53)` instead of equal. An
/// out-of-range `f` is handled first to keep `t as $int` from saturating; else
/// integer parts compare and `f`'s fraction breaks a tie.
macro_rules! impl_cmp_int_f64 {
    ($name:ident, $int:ty, $below:expr, $above:expr) => {
        #[inline]
        fn $name(n: $int, f: f64) -> Option<Ordering> {
            if f.is_nan() {
                return None;
            }
            if f < $below {
                return Some(Ordering::Greater);
            }
            if f >= $above {
                return Some(Ordering::Less);
            }
            let t = f.trunc();
            let ord = n.cmp(&(t as $int));
            Some(ord.then_with(|| 0.0_f64.partial_cmp(&(f - t)).unwrap_or(Ordering::Equal)))
        }
    };
}

impl_cmp_int_f64!(cmp_i64_f64, i64, i64::MIN as f64, TWO_POW_63);
impl_cmp_int_f64!(cmp_u64_f64, u64, 0.0, TWO_POW_64);

// String types support cross-type comparisons via string representation.

impl PartialOrd<Value> for str {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        match value {
            Value::String(s) => self.partial_cmp(s.as_ref()),
            // Collections and `None` have no scalar string form, so a string
            // must never order against them (see `as_comparable_str`).
            _ => value
                .as_comparable_str()
                .and_then(|s| self.partial_cmp(s.as_ref())),
        }
    }
}

impl PartialOrd<Value> for &str {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        (*self).partial_cmp(value)
    }
}

// Macro for string wrapper types that delegate to &str
macro_rules! impl_partial_ord_str_delegate {
    ($($t:ty),+ $(,)?) => {
        $(
            impl PartialOrd<Value> for $t {
                #[inline]
                fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
                    <$t as AsRef<str>>::as_ref(self).partial_cmp(value)
                }
            }
        )+
    };
}

impl_partial_ord_str_delegate!(String, Box<str>, Cow<'_, str>);

// macro for numeric PartialOrd<Value> implementations
macro_rules! impl_partial_ord_numeric {
    ($($t:ty),+ => $cast:ty) => {
        $(
            impl PartialOrd<Value> for $t {
                #[inline]
                fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
                    (*self as $cast).partial_cmp(value)
                }
            }
        )+
    };
}

// i64, u64, f64, f32 have manual implementations below.
impl_partial_ord_numeric!(i32, i16, i8, isize => i64);
impl_partial_ord_numeric!(u32, u16, u8, usize => u64);

/// Orders an [`f32`] field against a query value in [`f32`] precision.
///
/// The operand is narrowed to [`f32`] rather than widening `self` to [`f64`], so
/// the field is ordered in its declared precision, consistent with
/// [`PartialEq<Value>`] for `f32`. See [`Op::scalar_f32`](crate::operator::Op).
impl PartialOrd<Value> for f32 {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        match value {
            Value::Float(f) => self.partial_cmp(&(*f as f32)),
            Value::Int(n) => self.partial_cmp(&(*n as f32)),
            Value::Uint(u) => self.partial_cmp(&(*u as f32)),
            _ => None,
        }
    }
}

// Bool type

impl PartialOrd<Value> for bool {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        if let Value::Bool(b) = value {
            self.partial_cmp(b)
        } else {
            None
        }
    }
}

/// A value used in a DNF query condition.
///
/// Holds the right-hand side of a condition: scalars, collections (arrays and
/// sets), and map-target wrappers ([`AtKey`], [`Keys`], [`Values`]) for field
/// access on [`HashMap`](std::collections::HashMap) /
/// [`BTreeMap`](std::collections::BTreeMap) fields.
///
/// Strings use [`Box<str>`] since queries are built once and evaluated often.
/// Build values with the [`From`] impls or the `set_*` constructors.
///
/// `#[non_exhaustive]`: new variants may be added without a major bump.
///
/// [`AtKey`]: Self::AtKey
/// [`Keys`]: Self::Keys
/// [`Values`]: Self::Values
///
/// # Examples
///
/// ```
/// use dnf::Value;
///
/// let s: Value = "hello".into();
/// let n: Value = 42i64.into();
/// let v: Value = vec![1u64, 2, 3].into();
///
/// assert!(matches!(s, Value::String(_)));
/// assert!(matches!(n, Value::Int(42)));
/// assert!(matches!(v, Value::UintArray(_)));
/// ```
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(tag = "type", content = "value"))]
#[non_exhaustive]
pub enum Value {
    /// A UTF-8 string.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_str",
            deserialize_with = "deserialize_box_str"
        )
    )]
    String(Box<str>),
    /// A signed 64-bit integer.
    Int(i64),
    /// An unsigned 64-bit integer.
    Uint(u64),
    /// A 64-bit floating-point number.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// The absence of a value (null).
    None,
    /// An ordered array of strings.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_str_slice",
            deserialize_with = "deserialize_box_str_slice"
        )
    )]
    StringArray(Box<[Box<str>]>),
    /// An ordered array of signed integers.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_i64_slice",
            deserialize_with = "deserialize_box_i64_slice"
        )
    )]
    IntArray(Box<[i64]>),
    /// An ordered array of unsigned integers.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_u64_slice",
            deserialize_with = "deserialize_box_u64_slice"
        )
    )]
    UintArray(Box<[u64]>),
    /// An ordered array of floats.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_f64_slice",
            deserialize_with = "deserialize_box_f64_slice"
        )
    )]
    FloatArray(Box<[f64]>),
    /// An ordered array of booleans.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_box_bool_slice",
            deserialize_with = "deserialize_box_bool_slice"
        )
    )]
    BoolArray(Box<[bool]>),
    /// A set of strings (faster `ALL OF` / `ANY OF` lookups than
    /// [`StringArray`](Self::StringArray)).
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_string_set",
            deserialize_with = "deserialize_string_set"
        )
    )]
    StringSet(Box<HashSet<Box<str>>>),
    /// A set of signed integers.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_int_set",
            deserialize_with = "deserialize_int_set"
        )
    )]
    IntSet(Box<HashSet<i64>>),
    /// A set of unsigned integers.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_uint_set",
            deserialize_with = "deserialize_uint_set"
        )
    )]
    UintSet(Box<HashSet<u64>>),
    /// A set of booleans.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_bool_set",
            deserialize_with = "deserialize_bool_set"
        )
    )]
    BoolSet(Box<HashSet<bool>>),

    /// Map-targeted access at a specific key (`metadata["author"] == "Alice"`).
    ///
    /// First field is the map key; second is the value compared against the entry
    /// at that key.
    #[cfg_attr(
        feature = "serde",
        serde(
            serialize_with = "serialize_at_key",
            deserialize_with = "deserialize_at_key"
        )
    )]
    AtKey(Box<str>, Box<Value>),

    /// Map-targeted access against the set of keys
    /// (`metadata.@keys CONTAINS "author"`).
    Keys(Box<Value>),

    /// Map-targeted access against the set of values
    /// (`metadata.@values ANY OF ["v1", "v2"]`).
    Values(Box<Value>),
}

impl Value {
    // ==================== Map Target Constructors ====================

    /// Constructs an [`AtKey`](Self::AtKey) value addressing a specific map key.
    ///
    /// Use on map-typed fields to compare the entry at `key` against `value`.
    pub fn at_key(key: impl Into<Box<str>>, value: impl Into<Value>) -> Self {
        Value::AtKey(key.into(), Box::new(value.into()))
    }

    /// Constructs a [`Keys`](Self::Keys) value matching against map keys.
    pub fn keys(pattern: impl Into<Value>) -> Self {
        Value::Keys(Box::new(pattern.into()))
    }

    /// Constructs a [`Values`](Self::Values) value matching against map values.
    pub fn values(pattern: impl Into<Value>) -> Self {
        Value::Values(Box::new(pattern.into()))
    }

    /// Returns `true` if `self` is a map-targeted value.
    ///
    /// Map-targeted values ([`AtKey`](Self::AtKey), [`Keys`](Self::Keys),
    /// [`Values`](Self::Values)) are only valid on map-typed fields; query
    /// validation rejects them on scalar or iterable fields.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::Value;
    ///
    /// assert!(Value::at_key("k", 1).is_map_targeted());
    /// assert!(Value::keys("k").is_map_targeted());
    /// assert!(!Value::Int(42).is_map_targeted());
    /// ```
    pub fn is_map_targeted(&self) -> bool {
        match self {
            Value::AtKey(_, _) | Value::Keys(_) | Value::Values(_) => true,
            Value::String(_)
            | Value::Int(_)
            | Value::Uint(_)
            | Value::Float(_)
            | Value::Bool(_)
            | Value::None
            | Value::StringArray(_)
            | Value::IntArray(_)
            | Value::UintArray(_)
            | Value::FloatArray(_)
            | Value::BoolArray(_)
            | Value::StringSet(_)
            | Value::IntSet(_)
            | Value::UintSet(_)
            | Value::BoolSet(_) => false,
        }
    }

    /// Constructs a [`StringSet`](Self::StringSet) from any iterable of
    /// string-like values.
    ///
    /// Prefer a set over [`StringArray`](Self::StringArray) for `ALL OF` /
    /// `ANY OF`: O(1) membership lookup instead of O(n) search.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::Value;
    ///
    /// let v = Value::string_set(["a", "b", "c"]);
    /// assert!(matches!(v, Value::StringSet(_)));
    /// ```
    pub fn string_set<I, S>(values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let set: HashSet<Box<str>> = values.into_iter().map(|s| Box::from(s.as_ref())).collect();
        Value::StringSet(Box::new(set))
    }

    /// Constructs an [`IntSet`](Self::IntSet) from any iterable of [`i64`].
    ///
    /// See [`string_set`](Self::string_set) for why to prefer a set over
    /// [`IntArray`](Self::IntArray).
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::Value;
    ///
    /// let v = Value::int_set([1, 2, 3]);
    /// assert!(matches!(v, Value::IntSet(_)));
    /// ```
    pub fn int_set<I>(values: I) -> Self
    where
        I: IntoIterator<Item = i64>,
    {
        let set: HashSet<i64> = values.into_iter().collect();
        Value::IntSet(Box::new(set))
    }

    /// Constructs a [`UintSet`](Self::UintSet) from any iterable of [`u64`].
    ///
    /// See [`string_set`](Self::string_set) for why to prefer a set over
    /// [`UintArray`](Self::UintArray).
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::Value;
    ///
    /// let v = Value::uint_set([1u64, 2, 3]);
    /// assert!(matches!(v, Value::UintSet(_)));
    /// ```
    pub fn uint_set<I>(values: I) -> Self
    where
        I: IntoIterator<Item = u64>,
    {
        let set: HashSet<u64> = values.into_iter().collect();
        Value::UintSet(Box::new(set))
    }

    /// Constructs a [`BoolSet`](Self::BoolSet) from any iterable of [`bool`].
    ///
    /// See [`string_set`](Self::string_set) for why to prefer a set over
    /// [`BoolArray`](Self::BoolArray).
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::Value;
    ///
    /// let v = Value::bool_set([true, false]);
    /// assert!(matches!(v, Value::BoolSet(_)));
    /// ```
    pub fn bool_set<I>(values: I) -> Self
    where
        I: IntoIterator<Item = bool>,
    {
        let set: HashSet<bool> = values.into_iter().collect();
        Value::BoolSet(Box::new(set))
    }

    /// Returns a string form for the string operators (CONTAINS, STARTS WITH,
    /// ENDS WITH).
    ///
    /// Borrows via `Cow` when the value is already a string. `Value::None` yields
    /// `""`, not `"null"`, to keep a missing value distinct from the literal
    /// string "null" (`Display` still shows "null").
    #[inline]
    pub(crate) fn to_string_repr(&self) -> Cow<'_, str> {
        match self {
            Value::String(s) => Cow::Borrowed(s.as_ref()),
            Value::Int(i) => Cow::Owned(i.to_string()),
            Value::Uint(u) => Cow::Owned(u.to_string()),
            Value::Float(f) => Cow::Owned(f.to_string()),
            Value::Bool(b) => Cow::Owned(b.to_string()),
            Value::None => Cow::Borrowed(""),
            // Arrays, sets, and map wrappers delegate to Display.
            Value::StringArray(_)
            | Value::IntArray(_)
            | Value::UintArray(_)
            | Value::FloatArray(_)
            | Value::BoolArray(_)
            | Value::StringSet(_)
            | Value::IntSet(_)
            | Value::UintSet(_)
            | Value::BoolSet(_)
            | Value::AtKey(_, _)
            | Value::Keys(_)
            | Value::Values(_) => Cow::Owned(self.to_string()),
        }
    }

    /// Returns the string to compare against a string field, or `None` when this
    /// value has no scalar string form.
    ///
    /// [`Value::None`] is never equal to a string, not even `""`. Collections and
    /// map wrappers are excluded too: their bracketed `Display` must not make a
    /// string field equal to (or `CONTAINS`) an array. Centralizing the rule keeps
    /// equality and the string operators consistent.
    #[inline]
    pub(crate) fn as_comparable_str(&self) -> Option<Cow<'_, str>> {
        match self {
            Value::None => None,
            Value::StringArray(_)
            | Value::IntArray(_)
            | Value::UintArray(_)
            | Value::FloatArray(_)
            | Value::BoolArray(_)
            | Value::StringSet(_)
            | Value::IntSet(_)
            | Value::UintSet(_)
            | Value::BoolSet(_)
            | Value::AtKey(_, _)
            | Value::Keys(_)
            | Value::Values(_) => None,
            _ => Some(self.to_string_repr()),
        }
    }
}

/// Restricts [`DnfValue`] implementations to types defined in this crate.
mod sealed {
    /// Marker bound for types the library knows how to compare against [`Value`](super::Value).
    pub trait Sealed {}
}

/// A field element that can be compared against a query [`Value`].
///
/// The trait is sealed and implemented for the primitive, string, and [`Value`]
/// types the library supports. [`as_dnf_str`](Self::as_dnf_str) gives string
/// collections a borrowed fast path: they can be tested without allocating a
/// `Value::String` per operand. Numeric and boolean types use the default and
/// keep their existing comparison behaviour.
///
/// # Examples
///
/// ```
/// use dnf::{DnfValue, Value};
///
/// assert_eq!("rust".as_dnf_str(), Some("rust"));
/// assert_eq!(42u64.as_dnf_str(), None);
/// assert!(42u64 == Value::Uint(42));
/// ```
pub trait DnfValue: sealed::Sealed + PartialEq<Value> + PartialOrd<Value> {
    /// Returns a borrowed string view, or [`None`] for non-string values.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::DnfValue;
    ///
    /// let owned = String::from("hello");
    /// assert_eq!(owned.as_dnf_str(), Some("hello"));
    /// assert_eq!(7i64.as_dnf_str(), None);
    /// ```
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        None
    }
}

impl sealed::Sealed for str {}
impl DnfValue for str {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        Some(self)
    }
}

impl sealed::Sealed for &str {}
impl DnfValue for &str {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        Some(*self)
    }
}

impl sealed::Sealed for String {}
impl DnfValue for String {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        Some(self.as_str())
    }
}

impl sealed::Sealed for Box<str> {}
impl DnfValue for Box<str> {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        Some(self.as_ref())
    }
}

impl sealed::Sealed for Cow<'_, str> {}
impl DnfValue for Cow<'_, str> {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        Some(self.as_ref())
    }
}

/// Generates [`DnfValue`] impls for types with no borrowed string form.
macro_rules! impl_dnf_value_scalar {
    ($($t:ty),+ $(,)?) => {
        $(
            impl sealed::Sealed for $t {}
            impl DnfValue for $t {}
        )+
    };
}

impl_dnf_value_scalar!(i64, u64, f64, f32, bool, i32, i16, i8, isize, u32, u16, u8, usize);

impl sealed::Sealed for Value {}
impl DnfValue for Value {
    #[inline]
    fn as_dnf_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s.as_ref()),
            _ => None,
        }
    }
}

// Only `T == Value` (not `Value == T`): operator code only compares
// `field == query_value`.

// String types
impl PartialEq<Value> for str {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::String(s) => self == s.as_ref(),
            // A `None` operand is never a string, even though it renders as `""`.
            _ => other
                .as_comparable_str()
                .is_some_and(|s| self == s.as_ref()),
        }
    }
}

impl PartialEq<Value> for &str {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        (*self).eq(other)
    }
}

impl PartialEq<Value> for String {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        self.as_str().eq(other)
    }
}

impl PartialEq<Value> for Box<str> {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::String(s) => self == s,
            _ => other
                .as_comparable_str()
                .is_some_and(|s| self.as_ref() == s.as_ref()),
        }
    }
}

impl PartialEq<Value> for Cow<'_, str> {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::String(s) => self.as_ref() == s.as_ref(),
            _ => other
                .as_comparable_str()
                .is_some_and(|s| self.as_ref() == s.as_ref()),
        }
    }
}

// Numeric types
impl PartialEq<Value> for i64 {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::Int(n) => self == n,
            Value::Uint(u) => *self >= 0 && *self as u64 == *u,
            Value::Float(f) => cmp_i64_f64(*self, *f) == Some(Ordering::Equal),
            Value::String(s) => self.to_string() == s.as_ref(),
            _ => false,
        }
    }
}

impl PartialEq<Value> for u64 {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::Uint(u) => self == u,
            Value::Int(n) => *n >= 0 && *self == *n as u64,
            Value::Float(f) => cmp_u64_f64(*self, *f) == Some(Ordering::Equal),
            Value::String(s) => self.to_string() == s.as_ref(),
            _ => false,
        }
    }
}

impl PartialEq<Value> for f64 {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::Float(f) => self == f,
            Value::Int(n) => cmp_i64_f64(*n, *self) == Some(Ordering::Equal),
            Value::Uint(u) => cmp_u64_f64(*u, *self) == Some(Ordering::Equal),
            Value::String(s) => self.to_string() == s.as_ref(),
            _ => false,
        }
    }
}

impl PartialEq<Value> for bool {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::Bool(b) => self == b,
            Value::String(s) => s.as_ref() == if *self { "true" } else { "false" },
            _ => false,
        }
    }
}

// Macro for numeric PartialEq<Value> impls
macro_rules! impl_partial_eq_numeric {
    ($($t:ty),+ => $cast:ty) => {
        $(
            impl PartialEq<Value> for $t {
                #[inline]
                fn eq(&self, other: &Value) -> bool {
                    (*self as $cast).eq(other)
                }
            }
        )+
    };
}

impl_partial_eq_numeric!(i32, i16, i8, isize => i64);
impl_partial_eq_numeric!(u32, u16, u8, usize => u64);

/// Compares an [`f32`] field against a query value in [`f32`] precision.
///
/// The operand is narrowed to [`f32`] rather than widening `self` to [`f64`].
/// Widening both would expose the ~1.5e-9 gap between `0.1_f32 as f64` and
/// `0.1_f64`, so `0.1_f32` would not match `== 0.1` parsed from a string.
/// Narrowing compares both sides in the field's stored precision, via IEEE `==`.
impl PartialEq<Value> for f32 {
    #[inline]
    fn eq(&self, other: &Value) -> bool {
        match other {
            Value::Float(f) => *self == *f as f32,
            Value::Int(n) => *self == *n as f32,
            Value::Uint(u) => *self == *u as f32,
            Value::String(s) => self.to_string() == s.as_ref(),
            _ => false,
        }
    }
}

// Cross-type numeric comparisons avoid float-conversion precision loss.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Uint(a), Value::Uint(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::None, Value::None) => true,
            (Value::StringArray(a), Value::StringArray(b)) => a == b,
            (Value::IntArray(a), Value::IntArray(b)) => a == b,
            (Value::UintArray(a), Value::UintArray(b)) => a == b,
            (Value::FloatArray(a), Value::FloatArray(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x == y)
            }
            (Value::BoolArray(a), Value::BoolArray(b)) => a == b,
            (Value::StringSet(a), Value::StringSet(b)) => a == b,
            (Value::IntSet(a), Value::IntSet(b)) => a == b,
            (Value::UintSet(a), Value::UintSet(b)) => a == b,
            (Value::BoolSet(a), Value::BoolSet(b)) => a == b,
            // Map target wrappers
            (Value::AtKey(k1, v1), Value::AtKey(k2, v2)) => k1 == k2 && v1 == v2,
            (Value::Keys(v1), Value::Keys(v2)) => v1 == v2,
            (Value::Values(v1), Value::Values(v2)) => v1 == v2,
            // Cross-type numerics: avoid precision loss.
            (Value::Int(a), Value::Uint(b)) => {
                // Negative int can't equal a uint.
                if *a < 0 {
                    false
                } else {
                    *a as u64 == *b
                }
            }
            (Value::Uint(a), Value::Int(b)) => {
                if *b < 0 {
                    false
                } else {
                    *a == *b as u64
                }
            }
            // Int/Uint ↔ Float comparisons, exact (no precision loss above 2^53).
            (Value::Int(a), Value::Float(b)) => cmp_i64_f64(*a, *b) == Some(Ordering::Equal),
            (Value::Float(a), Value::Int(b)) => cmp_i64_f64(*b, *a) == Some(Ordering::Equal),
            (Value::Uint(a), Value::Float(b)) => cmp_u64_f64(*a, *b) == Some(Ordering::Equal),
            (Value::Float(a), Value::Uint(b)) => cmp_u64_f64(*b, *a) == Some(Ordering::Equal),
            // String vs non-string: compare as strings, but `None` is never a
            // string (see `as_comparable_str`).
            (Value::String(a), other) => other
                .as_comparable_str()
                .is_some_and(|s| a.as_ref() == s.as_ref()),
            (other, Value::String(b)) => other
                .as_comparable_str()
                .is_some_and(|s| s.as_ref() == b.as_ref()),
            _ => false,
        }
    }
}

// Only `T <=> Value` (not `Value <=> T`): operator code only compares
// `field > query_value`.

impl PartialOrd<Value> for i64 {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        match value {
            Value::Int(n) => self.partial_cmp(n),
            Value::Uint(u) => {
                if *self < 0 {
                    Some(Ordering::Less)
                } else {
                    (*self as u64).partial_cmp(u)
                }
            }
            Value::Float(f) => cmp_i64_f64(*self, *f),
            _ => None,
        }
    }
}

impl PartialOrd<Value> for u64 {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        match value {
            Value::Uint(u) => self.partial_cmp(u),
            Value::Int(n) => {
                if *n < 0 {
                    Some(Ordering::Greater)
                } else {
                    self.partial_cmp(&(*n as u64))
                }
            }
            Value::Float(f) => cmp_u64_f64(*self, *f),
            _ => None,
        }
    }
}

impl PartialOrd<Value> for f64 {
    #[inline]
    fn partial_cmp(&self, value: &Value) -> Option<Ordering> {
        match value {
            Value::Float(f) => self.partial_cmp(f),
            // Reverse because the helper orders the integer relative to `self`.
            Value::Int(n) => cmp_i64_f64(*n, *self).map(Ordering::reverse),
            Value::Uint(u) => cmp_u64_f64(*u, *self).map(Ordering::reverse),
            _ => None,
        }
    }
}

// Cross-type numeric comparisons avoid float-conversion precision loss.
impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Value::String(a), Value::String(b)) => a.partial_cmp(b),
            (Value::Int(a), Value::Int(b)) => a.partial_cmp(b),
            (Value::Uint(a), Value::Uint(b)) => a.partial_cmp(b),
            (Value::Float(a), Value::Float(b)) => a.partial_cmp(b),
            (Value::Bool(a), Value::Bool(b)) => a.partial_cmp(b),
            (Value::None, Value::None) => Some(Ordering::Equal),
            // Arrays: lexicographic.
            (Value::StringArray(a), Value::StringArray(b)) => a.partial_cmp(b),
            (Value::IntArray(a), Value::IntArray(b)) => a.partial_cmp(b),
            (Value::UintArray(a), Value::UintArray(b)) => a.partial_cmp(b),
            (Value::FloatArray(a), Value::FloatArray(b)) => {
                // Lexicographic comparison; elements use plain IEEE ordering.
                for (x, y) in a.iter().zip(b.iter()) {
                    match x.partial_cmp(y) {
                        Some(Ordering::Equal) => continue,
                        non_equal => return non_equal,
                    }
                }
                a.len().partial_cmp(&b.len())
            }
            (Value::BoolArray(a), Value::BoolArray(b)) => a.partial_cmp(b),
            // Sets are unordered: only `Equal` when equal, else `None`.
            (Value::StringSet(a), Value::StringSet(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Value::IntSet(a), Value::IntSet(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Value::UintSet(a), Value::UintSet(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            (Value::BoolSet(a), Value::BoolSet(b)) => {
                if a == b {
                    Some(Ordering::Equal)
                } else {
                    None
                }
            }
            // Map wrappers: compare key, then value.
            (Value::AtKey(k1, v1), Value::AtKey(k2, v2)) => {
                if k1 == k2 {
                    v1.partial_cmp(v2)
                } else {
                    k1.as_ref().partial_cmp(k2.as_ref())
                }
            }
            (Value::Keys(v1), Value::Keys(v2)) => v1.partial_cmp(v2),
            (Value::Values(v1), Value::Values(v2)) => v1.partial_cmp(v2),
            // Cross-type numerics: avoid precision loss.
            (Value::Int(a), Value::Uint(b)) => {
                // Negative int < any uint.
                if *a < 0 {
                    Some(Ordering::Less)
                } else {
                    (*a as u64).partial_cmp(b)
                }
            }
            (Value::Uint(a), Value::Int(b)) => {
                // Any uint > negative int.
                if *b < 0 {
                    Some(Ordering::Greater)
                } else {
                    a.partial_cmp(&(*b as u64))
                }
            }
            // Int/Uint ↔ Float comparisons, exact (no precision loss above 2^53).
            // `cmp_*` orders the integer relative to the float; reverse when the
            // float is on the left.
            (Value::Int(a), Value::Float(b)) => cmp_i64_f64(*a, *b),
            (Value::Float(a), Value::Int(b)) => cmp_i64_f64(*b, *a).map(Ordering::reverse),
            (Value::Uint(a), Value::Float(b)) => cmp_u64_f64(*a, *b),
            (Value::Float(a), Value::Uint(b)) => cmp_u64_f64(*b, *a).map(Ordering::reverse),
            // String vs non-string: scalar values only; collections and `None`
            // have no scalar string form (see `as_comparable_str`).
            (Value::String(a), other) => other
                .as_comparable_str()
                .and_then(|s| a.as_ref().partial_cmp(s.as_ref())),
            (other, Value::String(b)) => other
                .as_comparable_str()
                .and_then(|s| s.as_ref().partial_cmp(b.as_ref())),
            _ => None,
        }
    }
}

/// Returns the input with query-syntax metacharacters escaped.
/// Escaped characters: backslash, double quote, newline, tab, carriage return, forward slash.
fn escape_string(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => result.push_str("\\\\"),
            '"' => result.push_str("\\\""),
            '\n' => result.push_str("\\n"),
            '\t' => result.push_str("\\t"),
            '\r' => result.push_str("\\r"),
            '/' => result.push_str("\\/"),
            _ => result.push(ch),
        }
    }
    result
}

/// Formats a float, keeping a `.0` suffix on whole finite values so the query
/// parser round-trips them back to [`Value::Float`] instead of [`Value::Int`].
fn fmt_float(f: &mut fmt::Formatter<'_>, value: f64) -> fmt::Result {
    if value.is_finite() && value.fract() == 0.0 {
        write!(f, "{value}.0")
    } else {
        write!(f, "{value}")
    }
}

// Display helper for collection types.
macro_rules! fmt_collection {
    // Quoted variant (for strings)
    ($f:expr, $iter:expr, quoted) => {{
        write!($f, "[")?;
        for (i, val) in $iter.enumerate() {
            if i > 0 {
                write!($f, ", ")?;
            }
            write!($f, "\"{}\"", escape_string(val.as_ref()))?;
        }
        write!($f, "]")
    }};
    // Unquoted variant (for integers, bools)
    ($f:expr, $iter:expr) => {{
        write!($f, "[")?;
        for (i, val) in $iter.enumerate() {
            if i > 0 {
                write!($f, ", ")?;
            }
            write!($f, "{}", val)?;
        }
        write!($f, "]")
    }};
    // Float variant (keeps `.0` on whole values for round-tripping)
    ($f:expr, $iter:expr, floats) => {{
        write!($f, "[")?;
        for (i, val) in $iter.enumerate() {
            if i > 0 {
                write!($f, ", ")?;
            }
            fmt_float($f, *val)?;
        }
        write!($f, "]")
    }};
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::String(s) => write!(f, "\"{}\"", escape_string(s)),
            Value::Int(i) => write!(f, "{}", i),
            Value::Uint(u) => write!(f, "{}", u),
            Value::Float(fl) => fmt_float(f, *fl),
            Value::Bool(b) => write!(f, "{}", b),
            Value::None => write!(f, "null"),
            // Arrays
            Value::StringArray(arr) => fmt_collection!(f, arr.iter(), quoted),
            Value::IntArray(arr) => fmt_collection!(f, arr.iter()),
            Value::UintArray(arr) => fmt_collection!(f, arr.iter()),
            Value::FloatArray(arr) => fmt_collection!(f, arr.iter(), floats),
            Value::BoolArray(arr) => fmt_collection!(f, arr.iter()),
            // Sets (sorted so Display output is deterministic)
            Value::StringSet(set) => {
                let mut items: Vec<&str> = set.iter().map(Box::as_ref).collect();
                items.sort();
                fmt_collection!(f, items.iter(), quoted)
            }
            Value::IntSet(set) => {
                let mut items: Vec<i64> = set.iter().copied().collect();
                items.sort();
                fmt_collection!(f, items.iter())
            }
            Value::UintSet(set) => {
                let mut items: Vec<u64> = set.iter().copied().collect();
                items.sort();
                fmt_collection!(f, items.iter())
            }
            Value::BoolSet(set) => {
                let mut items: Vec<bool> = set.iter().copied().collect();
                items.sort();
                fmt_collection!(f, items.iter())
            }
            // Map target wrappers
            Value::AtKey(key, value) => write!(f, "@[\"{}\"]:{}", escape_string(key), value),
            Value::Keys(value) => write!(f, "@keys:{}", value),
            Value::Values(value) => write!(f, "@values:{}", value),
        }
    }
}

// Conversions for value creation; macros reduce numeric boilerplate.

/// Macro for `From<T>` -> Value
macro_rules! impl_from_owned {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<$ty> for Value {
                fn from(val: $ty) -> Self {
                    Value::$variant(val)
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<$src_ty> for Value {
                fn from(val: $src_ty) -> Self {
                    Value::$variant(val as $target_ty)
                }
            }
        )+
    };
}

// String conversions
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s.into_boxed_str())
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(Box::from(s))
    }
}

impl From<Box<str>> for Value {
    fn from(s: Box<str>) -> Self {
        Value::String(s)
    }
}

impl From<Cow<'_, str>> for Value {
    fn from(s: Cow<'_, str>) -> Self {
        Value::String(s.into_owned().into_boxed_str())
    }
}

// Direct (no cast needed)
impl_from_owned!(i64 => Int, u64 => Uint, f64 => Float, bool => Bool);

// Cast to target type
impl_from_owned!(i32, i16, i8, isize => i64, Int);
impl_from_owned!(u32, u16, u8, usize => u64, Uint);
impl_from_owned!(f32 => f64, Float);

// Macros for converting collections to Value.

/// Macro for `Vec<T>` -> Value
macro_rules! impl_from_vec {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<Vec<$ty>> for Value {
                fn from(v: Vec<$ty>) -> Self {
                    Value::$variant(v.into_boxed_slice())
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<Vec<$src_ty>> for Value {
                fn from(v: Vec<$src_ty>) -> Self {
                    let values: Vec<$target_ty> = v.into_iter().map(|x| x as $target_ty).collect();
                    Value::$variant(values.into_boxed_slice())
                }
            }
        )+
    };
}

/// Macro for `&Vec<T>` -> Value
macro_rules! impl_from_vec_ref {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<&Vec<$ty>> for Value {
                fn from(v: &Vec<$ty>) -> Self {
                    Value::$variant(Box::from(v.as_slice()))
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<&Vec<$src_ty>> for Value {
                fn from(v: &Vec<$src_ty>) -> Self {
                    let values: Vec<$target_ty> = v.iter().map(|&x| x as $target_ty).collect();
                    Value::$variant(values.into_boxed_slice())
                }
            }
        )+
    };
}

/// Macro for `&[T]` -> Value
macro_rules! impl_from_slice {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<&[$ty]> for Value {
                fn from(s: &[$ty]) -> Self {
                    Value::$variant(Box::from(s))
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<&[$src_ty]> for Value {
                fn from(s: &[$src_ty]) -> Self {
                    let values: Vec<$target_ty> = s.iter().map(|&x| x as $target_ty).collect();
                    Value::$variant(values.into_boxed_slice())
                }
            }
        )+
    };
}

// String needs Box<str> conversion.

impl From<Vec<String>> for Value {
    fn from(v: Vec<String>) -> Self {
        let box_strs: Vec<Box<str>> = v.into_iter().map(|s| s.into_boxed_str()).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<Vec<&str>> for Value {
    fn from(v: Vec<&str>) -> Self {
        let box_strs: Vec<Box<str>> = v.into_iter().map(Box::from).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<Vec<Box<str>>> for Value {
    fn from(v: Vec<Box<str>>) -> Self {
        Value::StringArray(v.into_boxed_slice())
    }
}

// Direct (no cast needed)
impl_from_vec!(i64 => IntArray, u64 => UintArray, f64 => FloatArray, bool => BoolArray);

// Cast to target type
impl_from_vec!(i32, i16, i8, isize => i64, IntArray);
impl_from_vec!(u32, u16, u8, usize => u64, UintArray);
impl_from_vec!(f32 => f64, FloatArray);

// Borrowed Vec<T> and slices convert without cloning: iterate and build
// Box-wrapped values directly. Used by the derive macro to evaluate fields
// without the extra clone allocation (`Value::from(&self.tags)`).

// String needs Box<str> conversion.
impl From<&Vec<String>> for Value {
    fn from(v: &Vec<String>) -> Self {
        let box_strs: Vec<Box<str>> = v.iter().map(|s| Box::from(s.as_str())).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<&Vec<&str>> for Value {
    fn from(v: &Vec<&str>) -> Self {
        let box_strs: Vec<Box<str>> = v.iter().map(|s| Box::from(*s)).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<&Vec<Cow<'_, str>>> for Value {
    fn from(v: &Vec<Cow<'_, str>>) -> Self {
        let box_strs: Vec<Box<str>> = v.iter().map(|s| Box::from(s.as_ref())).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<&Vec<Box<str>>> for Value {
    fn from(v: &Vec<Box<str>>) -> Self {
        Value::StringArray(v.clone().into_boxed_slice())
    }
}

// Direct (no cast needed)
impl_from_vec_ref!(i64 => IntArray, u64 => UintArray, f64 => FloatArray, bool => BoolArray);

// Cast to target type
impl_from_vec_ref!(i32, i16, i8, isize => i64, IntArray);
impl_from_vec_ref!(u32, u16, u8, usize => u64, UintArray);
impl_from_vec_ref!(f32 => f64, FloatArray);

// String slices need Box<str> conversion.
impl From<&[String]> for Value {
    fn from(s: &[String]) -> Self {
        let box_strs: Vec<Box<str>> = s.iter().map(|s| Box::from(s.as_str())).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

impl From<&[&str]> for Value {
    fn from(s: &[&str]) -> Self {
        let box_strs: Vec<Box<str>> = s.iter().map(|&s| Box::from(s)).collect();
        Value::StringArray(box_strs.into_boxed_slice())
    }
}

// Direct (no cast needed)
impl_from_slice!(i64 => IntArray, u64 => UintArray, f64 => FloatArray, bool => BoolArray);

// Cast to target type
impl_from_slice!(i32, i16, i8, isize => i64, IntArray);
impl_from_slice!(u32, u16, u8, usize => u64, UintArray);
impl_from_slice!(f32 => f64, FloatArray);

// HashSet<T> converts by iterating; order is not preserved.

/// Macro for `HashSet<T>` and `&HashSet<T>` -> Value
macro_rules! impl_from_hashset {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<&HashSet<$ty>> for Value {
                fn from(set: &HashSet<$ty>) -> Self {
                    let set_clone: HashSet<$ty> = set.iter().copied().collect();
                    Value::$variant(Box::new(set_clone))
                }
            }

            impl From<HashSet<$ty>> for Value {
                fn from(set: HashSet<$ty>) -> Self {
                    Value::$variant(Box::new(set))
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<&HashSet<$src_ty>> for Value {
                fn from(set: &HashSet<$src_ty>) -> Self {
                    let values: HashSet<$target_ty> = set.iter().map(|&v| v as $target_ty).collect();
                    Value::$variant(Box::new(values))
                }
            }

            impl From<HashSet<$src_ty>> for Value {
                fn from(set: HashSet<$src_ty>) -> Self {
                    let values: HashSet<$target_ty> = set.into_iter().map(|v| v as $target_ty).collect();
                    Value::$variant(Box::new(values))
                }
            }
        )+
    };
}

// String needs Box conversion.
impl From<&HashSet<String>> for Value {
    fn from(set: &HashSet<String>) -> Self {
        let box_strs: HashSet<Box<str>> = set.iter().map(|s| Box::from(s.as_str())).collect();
        Value::StringSet(Box::new(box_strs))
    }
}

impl From<HashSet<String>> for Value {
    fn from(set: HashSet<String>) -> Self {
        let box_strs: HashSet<Box<str>> = set.into_iter().map(|s| s.into_boxed_str()).collect();
        Value::StringSet(Box::new(box_strs))
    }
}

impl From<&HashSet<&str>> for Value {
    fn from(set: &HashSet<&str>) -> Self {
        let box_strs: HashSet<Box<str>> = set.iter().map(|s| Box::from(*s)).collect();
        Value::StringSet(Box::new(box_strs))
    }
}

impl From<&HashSet<Cow<'_, str>>> for Value {
    fn from(set: &HashSet<Cow<'_, str>>) -> Self {
        let box_strs: HashSet<Box<str>> = set.iter().map(|s| Box::from(s.as_ref())).collect();
        Value::StringSet(Box::new(box_strs))
    }
}

impl From<&HashSet<Box<str>>> for Value {
    fn from(set: &HashSet<Box<str>>) -> Self {
        Value::StringSet(Box::new(set.clone()))
    }
}

// Direct (no cast needed)
impl_from_hashset!(i64 => IntSet, u64 => UintSet, bool => BoolSet);

// Cast to target type
impl_from_hashset!(i32, i16, i8, isize => i64, IntSet);
impl_from_hashset!(u32, u16, u8, usize => u64, UintSet);

/// Macro for `From<&T>` -> Value
macro_rules! impl_from_ref {
    // Direct: $ty => $variant (no casting)
    ($($ty:ty => $variant:ident),+ $(,)?) => {
        $(
            impl From<&$ty> for Value {
                fn from(val: &$ty) -> Self {
                    Value::$variant(*val)
                }
            }
        )+
    };
    // Cast: $types => $target, $variant
    ($($src_ty:ty),+ => $target_ty:ty, $variant:ident) => {
        $(
            impl From<&$src_ty> for Value {
                fn from(val: &$src_ty) -> Self {
                    Value::$variant(*val as $target_ty)
                }
            }
        )+
    };
}

// Direct (no cast needed)
impl_from_ref!(i64 => Int, u64 => Uint, f64 => Float, bool => Bool);

// Cast to target type
impl_from_ref!(i32, i16, i8, isize => i64, Int);
impl_from_ref!(u32, u16, u8, usize => u64, Uint);
impl_from_ref!(f32 => f64, Float);

// String reference.
impl From<&String> for Value {
    fn from(val: &String) -> Self {
        Value::String(Box::from(val.as_str()))
    }
}

// Cow<str> reference.
impl From<&Cow<'_, str>> for Value {
    fn from(val: &Cow<'_, str>) -> Self {
        Value::String(Box::from(val.as_ref()))
    }
}

impl From<&Box<str>> for Value {
    fn from(val: &Box<str>) -> Self {
        Value::String(val.clone())
    }
}

// Option<T> is handled in the derive macro (match the Option, `Value::from`
// the inner value or `Value::None`) to avoid recursive trait-bound issues.

// Serde helpers for Box-wrapped types; macros reduce boilerplate.

// Box<str>: a single string, not an array.
#[cfg(feature = "serde")]
#[expect(
    clippy::borrowed_box,
    reason = "serde serialize signature requires &Box<str>"
)]
fn serialize_box_str<S>(boxed: &Box<str>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    serializer.serialize_str(boxed.as_ref())
}

#[cfg(feature = "serde")]
fn deserialize_box_str<'de, D>(deserializer: D) -> Result<Box<str>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let s = String::deserialize(deserializer)?;
    Ok(s.into_boxed_str())
}

/// Generates serde helpers for `Box<[T]>` array types.
#[cfg(feature = "serde")]
macro_rules! impl_serde_box_slice {
    ($ty:ty, $ser_name:ident, $de_name:ident) => {
        fn $ser_name<S>(boxed: &Box<[$ty]>, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            use serde::Serialize;
            boxed.as_ref().serialize(serializer)
        }

        fn $de_name<'de, D>(deserializer: D) -> Result<Box<[$ty]>, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            use serde::Deserialize;
            let vec = Vec::<$ty>::deserialize(deserializer)?;
            Ok(vec.into_boxed_slice())
        }
    };
}

/// Generates serde helpers for `Box<HashSet<T>>` set types.
#[cfg(feature = "serde")]
macro_rules! impl_serde_box_hashset {
    ($ty:ty, $ser_name:ident, $de_name:ident) => {
        fn $ser_name<S>(set: &Box<HashSet<$ty>>, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            use serde::Serialize;
            set.as_ref().serialize(serializer)
        }

        fn $de_name<'de, D>(deserializer: D) -> Result<Box<HashSet<$ty>>, D::Error>
        where
            D: serde::Deserializer<'de>,
        {
            use serde::Deserialize;
            let set = HashSet::<$ty>::deserialize(deserializer)?;
            Ok(Box::new(set))
        }
    };
}

// Generate serde helpers for array types
#[cfg(feature = "serde")]
impl_serde_box_slice!(Box<str>, serialize_box_str_slice, deserialize_box_str_slice);
#[cfg(feature = "serde")]
impl_serde_box_slice!(i64, serialize_box_i64_slice, deserialize_box_i64_slice);
#[cfg(feature = "serde")]
impl_serde_box_slice!(u64, serialize_box_u64_slice, deserialize_box_u64_slice);
#[cfg(feature = "serde")]
impl_serde_box_slice!(f64, serialize_box_f64_slice, deserialize_box_f64_slice);
#[cfg(feature = "serde")]
impl_serde_box_slice!(bool, serialize_box_bool_slice, deserialize_box_bool_slice);

// Generate serde helpers for set types
#[cfg(feature = "serde")]
impl_serde_box_hashset!(Box<str>, serialize_string_set, deserialize_string_set);
#[cfg(feature = "serde")]
impl_serde_box_hashset!(i64, serialize_int_set, deserialize_int_set);
#[cfg(feature = "serde")]
impl_serde_box_hashset!(u64, serialize_uint_set, deserialize_uint_set);
#[cfg(feature = "serde")]
impl_serde_box_hashset!(bool, serialize_bool_set, deserialize_bool_set);

// AtKey: (Box<str>, Box<Value>) -> { "key": "...", "value": ... }
#[cfg(feature = "serde")]
#[expect(
    clippy::borrowed_box,
    reason = "serde serialize signature requires &Box<str>"
)]
fn serialize_at_key<S>(key: &Box<str>, value: &Value, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeStruct;
    let mut s = serializer.serialize_struct("AtKey", 2)?;
    s.serialize_field("key", key.as_ref())?;
    s.serialize_field("inner", value)?;
    s.end()
}

#[cfg(feature = "serde")]
fn deserialize_at_key<'de, D>(deserializer: D) -> Result<(Box<str>, Box<Value>), D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct AtKeyHelper {
        key: String,
        inner: Value,
    }
    let helper = AtKeyHelper::deserialize(deserializer)?;
    Ok((helper.key.into_boxed_str(), Box::new(helper.inner)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dnf_value_as_dnf_str() {
        // (actual, expected, description) — each row uses a different type, so
        // the view is computed at the call site.
        let owned = String::from("owned");
        let boxed: Box<str> = "boxed".into();
        let borrowed: Cow<'_, str> = Cow::Borrowed("borrowed");
        let value_str = Value::from("value");
        let value_int = Value::Int(1);

        let cases: Vec<(Option<&str>, Option<&str>, &str)> = vec![
            ("literal".as_dnf_str(), Some("literal"), "&str"),
            (owned.as_dnf_str(), Some("owned"), "String"),
            (boxed.as_dnf_str(), Some("boxed"), "Box<str>"),
            (borrowed.as_dnf_str(), Some("borrowed"), "Cow<str>"),
            (42i64.as_dnf_str(), None, "i64"),
            (42u32.as_dnf_str(), None, "u32"),
            (4.2f64.as_dnf_str(), None, "f64"),
            (true.as_dnf_str(), None, "bool"),
            (value_str.as_dnf_str(), Some("value"), "Value::String"),
            (value_int.as_dnf_str(), None, "Value::Int"),
        ];

        for (actual, expected, desc) in cases {
            assert_eq!(actual, expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_escape_string() {
        let cases = vec![
            // (input, expected, description)
            ("simple", "simple", "no escapes"),
            ("with \"quotes\"", "with \\\"quotes\\\"", "double quotes"),
            ("with\\backslash", "with\\\\backslash", "backslash"),
            ("with\nnewline", "with\\nnewline", "newline"),
            ("with\ttab", "with\\ttab", "tab"),
            ("with/slash", "with\\/slash", "forward slash"),
            (
                "C:\\Path\\To\\File",
                "C:\\\\Path\\\\To\\\\File",
                "windows path",
            ),
            (
                "He said \"Hello\"\nNext line",
                "He said \\\"Hello\\\"\\nNext line",
                "mixed quotes and newline",
            ),
        ];
        for (input, expected, desc) in cases {
            assert_eq!(escape_string(input), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_value_set_display_sorted() {
        // Set Display output must be sorted & deterministic.
        let cases: Vec<(Value, &str, &str)> = vec![
            (
                Value::StringSet(Box::new(
                    ["delta".into(), "alpha".into(), "charlie".into()]
                        .into_iter()
                        .collect(),
                )),
                r#"["alpha", "charlie", "delta"]"#,
                "string set",
            ),
            (
                Value::IntSet(Box::new([3i64, -1, 10, 2].into_iter().collect())),
                "[-1, 2, 3, 10]",
                "int set",
            ),
            (
                Value::UintSet(Box::new([5u64, 0, 42, 1].into_iter().collect())),
                "[0, 1, 5, 42]",
                "uint set",
            ),
            (
                Value::BoolSet(Box::new([true, false].into_iter().collect())),
                "[false, true]",
                "bool set",
            ),
        ];
        for (value, expected, desc) in cases {
            assert_eq!(value.to_string(), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_value_display_with_escapes() {
        let cases: Vec<(Value, &str, &str)> = vec![
            (
                Value::String(Box::from("He said \"Hello\"")),
                r#""He said \"Hello\"""#,
                "string with quotes",
            ),
            (
                Value::String(Box::from("C:\\Users\\Test")),
                r#""C:\\Users\\Test""#,
                "string with backslashes",
            ),
            (
                Value::String(Box::from("Line1\nLine2\tTabbed")),
                r#""Line1\nLine2\tTabbed""#,
                "string with newlines and tabs",
            ),
            (
                Value::String(Box::from("https://example.com")),
                r#""https:\/\/example.com""#,
                "string with forward slashes",
            ),
            (
                Value::from(vec![
                    "simple".to_string(),
                    "with \"quotes\"".to_string(),
                    "with\\slash".to_string(),
                ]),
                r#"["simple", "with \"quotes\"", "with\\slash"]"#,
                "string array with special characters",
            ),
        ];
        for (value, expected, desc) in cases {
            assert_eq!(value.to_string(), expected, "Failed: {}", desc);
        }
    }

    // ==================== Data-Driven Equality Tests ====================

    #[test]
    fn test_same_type_equality() {
        let test_cases = vec![
            // (left, right, expected_eq, description)
            (Value::Int(42), Value::Int(42), true, "int == int"),
            (Value::Int(42), Value::Int(43), false, "int != int"),
            (Value::Uint(42), Value::Uint(42), true, "uint == uint"),
            (
                Value::Float(3.34),
                Value::Float(3.34),
                true,
                "float == float",
            ),
            (Value::Bool(true), Value::Bool(true), true, "bool == bool"),
            (Value::Bool(true), Value::Bool(false), false, "bool != bool"),
            (
                Value::from("hello"),
                Value::from("hello"),
                true,
                "str == str",
            ),
            (
                Value::from("hello"),
                Value::from("world"),
                false,
                "str != str",
            ),
            (Value::None, Value::None, true, "none == none"),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left == right, expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_cross_type_equality() {
        let test_cases = vec![
            // Int <-> Uint
            (
                Value::Int(42),
                Value::Uint(42),
                true,
                "positive int == uint",
            ),
            (
                Value::Uint(42),
                Value::Int(42),
                true,
                "uint == positive int",
            ),
            (
                Value::Int(-1),
                Value::Uint(0),
                false,
                "negative int != uint",
            ),
            (
                Value::Int(-42),
                Value::Uint(42),
                false,
                "negative int != uint (same abs)",
            ),
            // Int <-> Float
            (Value::Int(42), Value::Float(42.0), true, "int == float"),
            (Value::Float(42.0), Value::Int(42), true, "float == int"),
            // Uint <-> Float
            (Value::Uint(42), Value::Float(42.0), true, "uint == float"),
            (Value::Float(42.0), Value::Uint(42), true, "float == uint"),
            // String <-> numeric (uses string representation)
            (
                Value::from("42"),
                Value::Int(42),
                true,
                "string '42' == int 42",
            ),
            (
                Value::from("42"),
                Value::Uint(42),
                true,
                "string '42' == uint 42",
            ),
            (
                Value::from("3.34"),
                Value::Float(3.34),
                true,
                "string == float (representation)",
            ),
            (
                Value::from("true"),
                Value::Bool(true),
                true,
                "string 'true' == bool true",
            ),
            (
                Value::from("false"),
                Value::Bool(false),
                true,
                "string 'false' == bool false",
            ),
            // None comparisons
            (Value::None, Value::Int(0), false, "none != int"),
            (Value::None, Value::Bool(false), false, "none != bool"),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left == right, expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_int_float_equality_is_exact_above_2_pow_53() {
        // Regression for E7: integer <-> float equality must not round through
        // `as f64`, which collapses distinct large integers onto one float.
        const P53: i64 = 1 << 53; // 9_007_199_254_740_992, exactly representable
        let two_pow_53 = P53 as f64;

        // (left, right, expected, description)
        let cases: Vec<(Value, Value, bool, &str)> = vec![
            (
                Value::Int(P53),
                Value::Float(two_pow_53),
                true,
                "2^53 == 2^53.0",
            ),
            (
                Value::Int(P53 + 1),
                Value::Float(two_pow_53),
                false,
                "2^53 + 1 != 2^53.0 (was true via rounding)",
            ),
            (
                Value::Float(two_pow_53),
                Value::Int(P53 + 1),
                false,
                "2^53.0 != 2^53 + 1 (symmetric)",
            ),
            (
                Value::Uint(P53 as u64 + 1),
                Value::Float(two_pow_53),
                false,
                "uint 2^53 + 1 != 2^53.0",
            ),
            // Exactly representable integers still compare equal.
            (
                Value::Int(1 << 60),
                Value::Float((1i64 << 60) as f64),
                true,
                "2^60 == 2^60.0",
            ),
            // A float with a fractional part never equals an integer.
            (Value::Int(42), Value::Float(42.5), false, "42 != 42.5"),
            (
                Value::Uint(42),
                Value::Float(42.5),
                false,
                "uint 42 != 42.5",
            ),
            // Out-of-range floats never equal an in-range integer.
            (Value::Int(0), Value::Float(1e300), false, "0 != 1e300"),
            (Value::Uint(0), Value::Float(-1.0), false, "uint 0 != -1.0"),
        ];

        for (left, right, expected, desc) in cases {
            assert_eq!(left == right, expected, "Failed: {desc}");
            // `PartialEq<Value>` scalar impls must agree with `Value == Value`.
            if let (Value::Int(n), Value::Float(f)) = (&left, &right) {
                assert_eq!(*n == right, expected, "Failed (i64 impl): {desc}");
                assert_eq!(*f == left, expected, "Failed (f64 impl): {desc}");
            }
        }
    }

    #[test]
    fn test_float_equality_uses_plain_ieee_not_epsilon() {
        // Regression for E4: equality must be plain IEEE `==`, not an absolute
        // `f64::EPSILON` tolerance (which is a no-op above ~2.0 yet wrongly
        // fuses tiny distinct values, breaking transitivity).
        let cases: Vec<(Value, Value, bool, &str)> = vec![
            // Distinct values one ULP apart are NOT equal (epsilon would agree
            // here only because both are < 2.0, but the point is exactness).
            (
                Value::Float(1.0),
                Value::Float(1.0 + f64::EPSILON),
                false,
                "1.0 != 1.0 + EPSILON",
            ),
            // Below ~2.0 the old absolute epsilon fused distinct tiny values.
            (
                Value::Float(1e-17),
                Value::Float(2e-17),
                false,
                "1e-17 != 2e-17",
            ),
            // Above 2.0 the old epsilon was a no-op; exact equality still holds.
            (Value::Float(1e9), Value::Float(1e9), true, "1e9 == 1e9"),
            (Value::Float(2.71), Value::Float(2.71), true, "2.71 == 2.71"),
            // Signed zero and NaN follow IEEE rules.
            (Value::Float(0.0), Value::Float(-0.0), true, "0.0 == -0.0"),
            (
                Value::Float(f64::NAN),
                Value::Float(f64::NAN),
                false,
                "NaN != NaN",
            ),
        ];

        for (left, right, expected, desc) in cases {
            assert_eq!(left == right, expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_numeric_eq_and_cmp_are_consistent() {
        // Regression for E4: `a == b` must hold exactly when `a.partial_cmp(b)`
        // is `Some(Equal)`. The old epsilon-snapping could report `Equal` from
        // `eq` while `partial_cmp` returned `Less`, and vice versa.
        const P53: i64 = 1 << 53;
        let cases: Vec<(Value, Value, &str)> = vec![
            (
                Value::Float(1.0),
                Value::Float(1.0 + f64::EPSILON),
                "1.0 vs 1.0+EPSILON",
            ),
            (
                Value::Int(P53 + 1),
                Value::Float(P53 as f64),
                "2^53+1 vs 2^53.0",
            ),
            (
                Value::Float(P53 as f64),
                Value::Int(P53 + 1),
                "2^53.0 vs 2^53+1",
            ),
            (
                Value::Uint(P53 as u64 + 1),
                Value::Float(P53 as f64),
                "uint 2^53+1 vs 2^53.0",
            ),
            (Value::Int(42), Value::Float(42.0), "42 vs 42.0"),
            (Value::Float(42.5), Value::Int(42), "42.5 vs 42"),
            (Value::Uint(7), Value::Float(7.0), "uint 7 vs 7.0"),
        ];

        for (left, right, desc) in cases {
            let eq = left == right;
            let cmp_equal = left.partial_cmp(&right) == Some(Ordering::Equal);
            assert_eq!(eq, cmp_equal, "eq/cmp disagree for {desc}");
        }
    }

    // ==================== Data-Driven Ordering Tests ====================

    #[test]
    fn test_same_type_ordering() {
        let test_cases = vec![
            // (left, right, expected_ordering, description)
            (
                Value::Int(10),
                Value::Int(5),
                Some(Ordering::Greater),
                "int > int",
            ),
            (
                Value::Int(5),
                Value::Int(10),
                Some(Ordering::Less),
                "int < int",
            ),
            (
                Value::Int(5),
                Value::Int(5),
                Some(Ordering::Equal),
                "int == int",
            ),
            (
                Value::Uint(10),
                Value::Uint(5),
                Some(Ordering::Greater),
                "uint > uint",
            ),
            (
                Value::Float(10.5),
                Value::Float(5.5),
                Some(Ordering::Greater),
                "float > float",
            ),
            (
                Value::from("b"),
                Value::from("a"),
                Some(Ordering::Greater),
                "str > str",
            ),
            (
                Value::from("a"),
                Value::from("b"),
                Some(Ordering::Less),
                "str < str",
            ),
            (
                Value::Bool(true),
                Value::Bool(false),
                Some(Ordering::Greater),
                "true > false",
            ),
            (
                Value::None,
                Value::None,
                Some(Ordering::Equal),
                "none == none",
            ),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left.partial_cmp(&right), expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_cross_type_ordering() {
        let test_cases = vec![
            // Int <-> Uint
            (
                Value::Int(-1),
                Value::Uint(0),
                Some(Ordering::Less),
                "negative int < uint",
            ),
            (
                Value::Int(-1000),
                Value::Uint(1),
                Some(Ordering::Less),
                "negative int < any uint",
            ),
            (
                Value::Int(10),
                Value::Uint(5),
                Some(Ordering::Greater),
                "positive int > smaller uint",
            ),
            (
                Value::Int(5),
                Value::Uint(10),
                Some(Ordering::Less),
                "positive int < larger uint",
            ),
            (
                Value::Int(42),
                Value::Uint(42),
                Some(Ordering::Equal),
                "int == uint (same value)",
            ),
            (
                Value::Uint(0),
                Value::Int(-1),
                Some(Ordering::Greater),
                "uint > negative int",
            ),
            // Int <-> Float
            (
                Value::Int(10),
                Value::Float(5.5),
                Some(Ordering::Greater),
                "int > float",
            ),
            (
                Value::Float(10.5),
                Value::Int(10),
                Some(Ordering::Greater),
                "float > int",
            ),
            // Uint <-> Float
            (
                Value::Uint(10),
                Value::Float(5.5),
                Some(Ordering::Greater),
                "uint > float",
            ),
            (
                Value::Float(10.5),
                Value::Uint(10),
                Some(Ordering::Greater),
                "float > uint",
            ),
            // None with other types
            (
                Value::None,
                Value::Int(0),
                None,
                "none vs int: incomparable",
            ),
            (
                Value::Int(0),
                Value::None,
                None,
                "int vs none: incomparable",
            ),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left.partial_cmp(&right), expected, "Failed: {}", desc);
        }
    }

    // ==================== Large Number Precision Tests ====================

    #[test]
    fn test_large_number_precision() {
        const MAX_SAFE_INT: u64 = 9_007_199_254_740_992; // 2^53
        const LARGE_VAL: u64 = 1u64 << 54;

        let test_cases = vec![
            // Same type comparisons maintain precision
            (
                Value::Uint(LARGE_VAL + 1),
                Value::Uint(LARGE_VAL + 1),
                true,
                "large uint == large uint",
            ),
            (
                Value::Uint(LARGE_VAL + 1),
                Value::Uint(LARGE_VAL + 2),
                false,
                "large uint != different large uint",
            ),
            // Cross-type with large values
            (
                Value::Int(MAX_SAFE_INT as i64 + 1),
                Value::Uint(MAX_SAFE_INT + 1),
                true,
                "large int == large uint",
            ),
            // Boundary values
            (
                Value::Int(i64::MAX),
                Value::Uint(i64::MAX as u64),
                true,
                "max i64 == uint",
            ),
            (
                Value::Int(i64::MIN),
                Value::Uint(0),
                false,
                "min i64 != uint 0",
            ),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left == right, expected, "Failed: {}", desc);
        }

        // Ordering with large values
        assert_eq!(
            Value::Uint(MAX_SAFE_INT + 1).partial_cmp(&Value::Uint(MAX_SAFE_INT + 3)),
            Some(Ordering::Less),
            "Large uint ordering preserved"
        );

        // Max values ordering
        assert!(
            Value::Uint(u64::MAX) > Value::Int(i64::MAX),
            "max u64 > max i64"
        );
        assert!(Value::Int(i64::MIN) < Value::Uint(0), "min i64 < uint 0");
    }

    // ==================== Array Tests (Data-Driven) ====================

    #[test]
    fn test_array_from_conversions() {
        // Test that various types correctly convert to the expected array variant
        assert!(matches!(Value::from(vec!["a", "b"]), Value::StringArray(_)));
        assert!(matches!(
            Value::from(vec!["hello".to_string()]),
            Value::StringArray(_)
        ));
        assert!(matches!(Value::from(vec![1i64, 2]), Value::IntArray(_)));
        assert!(matches!(Value::from(vec![1i32, 2]), Value::IntArray(_)));
        assert!(matches!(Value::from(vec![1u64, 2]), Value::UintArray(_)));
        assert!(matches!(Value::from(vec![1u32, 2]), Value::UintArray(_)));
        assert!(matches!(
            Value::from(vec![1.0f64, 2.0]),
            Value::FloatArray(_)
        ));
        assert!(matches!(
            Value::from(vec![1.0f32, 2.0]),
            Value::FloatArray(_)
        ));
        assert!(matches!(
            Value::from(vec![true, false]),
            Value::BoolArray(_)
        ));
    }

    #[test]
    fn test_array_equality() {
        let test_cases: Vec<(Value, Value, bool, &str)> = vec![
            (
                Value::from(vec!["a", "b"]),
                Value::from(vec!["a", "b"]),
                true,
                "string arrays equal",
            ),
            (
                Value::from(vec!["a", "b"]),
                Value::from(vec!["a", "c"]),
                false,
                "string arrays differ",
            ),
            (
                Value::from(vec![1i64, 2]),
                Value::from(vec![1i64, 2]),
                true,
                "int arrays equal",
            ),
            (
                Value::from(vec![1i64, 2]),
                Value::from(vec![1i64, 3]),
                false,
                "int arrays differ",
            ),
            (
                Value::from(vec![1u64, 2]),
                Value::from(vec![1u64, 2]),
                true,
                "uint arrays equal",
            ),
            (
                Value::from(vec![1.0, 2.0]),
                Value::from(vec![1.0, 2.0]),
                true,
                "float arrays equal",
            ),
            (
                Value::from(vec![true, false]),
                Value::from(vec![true, false]),
                true,
                "bool arrays equal",
            ),
            // Different lengths
            (
                Value::from(vec![1i64, 2]),
                Value::from(vec![1i64, 2, 3]),
                false,
                "different length arrays",
            ),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left == right, expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_array_ordering() {
        let test_cases: Vec<(Value, Value, Ordering, &str)> = vec![
            (
                Value::from(vec!["a", "b"]),
                Value::from(vec!["a", "c"]),
                Ordering::Less,
                "string array lexicographic",
            ),
            (
                Value::from(vec!["a"]),
                Value::from(vec!["a", "b"]),
                Ordering::Less,
                "shorter array < longer",
            ),
            (
                Value::from(vec![1i64, 2]),
                Value::from(vec![1i64, 3]),
                Ordering::Less,
                "int array lexicographic",
            ),
            (
                Value::from(vec![1u64, 2]),
                Value::from(vec![1u64, 3]),
                Ordering::Less,
                "uint array lexicographic",
            ),
            (
                Value::from(vec![1.0, 2.0]),
                Value::from(vec![1.0, 3.0]),
                Ordering::Less,
                "float array lexicographic",
            ),
            (
                Value::from(vec![false, false]),
                Value::from(vec![false, true]),
                Ordering::Less,
                "bool array lexicographic",
            ),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left.partial_cmp(&right), Some(expected), "Failed: {}", desc);
        }
    }

    #[test]
    fn test_array_display() {
        let test_cases = vec![
            (Value::from(vec!["a", "b", "c"]), "[\"a\", \"b\", \"c\"]"),
            (Value::from(vec![1i64, 2, 3]), "[1, 2, 3]"),
            (Value::from(vec![1u64, 2, 3]), "[1, 2, 3]"),
            (Value::from(vec![1.5, 2.5]), "[1.5, 2.5]"),
            (Value::from(vec![100.0, 2.5]), "[100.0, 2.5]"),
            (Value::from(vec![true, false]), "[true, false]"),
            (Value::IntArray(Vec::<i64>::new().into_boxed_slice()), "[]"),
        ];

        for (value, expected) in test_cases {
            assert_eq!(value.to_string(), expected);
        }
    }

    #[test]
    fn test_float_display_keeps_decimal_point() {
        // Whole finite floats keep a `.0` so they parse back as `Float`
        // rather than `Int`; non-finite values keep their usual spelling.
        let test_cases = vec![
            (Value::Float(100.0), "100.0"),
            (Value::Float(-0.0), "-0.0"),
            (Value::Float(2.5), "2.5"),
            (Value::Float(f64::INFINITY), "inf"),
            (Value::Float(f64::NAN), "NaN"),
        ];

        for (value, expected) in test_cases {
            assert_eq!(value.to_string(), expected);
        }
    }

    // ==================== Corner Cases ====================

    #[test]
    fn test_zero_values() {
        let test_cases = vec![
            (Value::Int(0), Value::Int(0), true, "int 0 == int 0"),
            (Value::Uint(0), Value::Uint(0), true, "uint 0 == uint 0"),
            (
                Value::Float(0.0),
                Value::Float(0.0),
                true,
                "float 0 == float 0",
            ),
            (Value::Float(-0.0), Value::Float(0.0), true, "-0.0 == 0.0"),
            (Value::Int(0), Value::Uint(0), true, "int 0 == uint 0"),
            (Value::Float(0.0), Value::Int(0), true, "float 0 == int 0"),
        ];

        for (left, right, expected, desc) in test_cases {
            assert_eq!(left == right, expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_empty_values() {
        // Empty string
        assert_eq!(Value::from(""), Value::from(""));
        assert_ne!(Value::from(""), Value::from("x"));

        // Empty arrays
        let empty_int = Value::IntArray(vec![].into_boxed_slice());
        let empty_int2 = Value::IntArray(vec![].into_boxed_slice());
        assert_eq!(empty_int, empty_int2);

        // None
        assert_eq!(Value::None, Value::None);
        assert_ne!(Value::None, Value::Int(0));
    }

    // Exercising the owned-string `PartialEq<Value>` impls (`String`, `Box<str>`)
    // is the point here, so comparing an owned instance is intentional.
    #[expect(
        clippy::cmp_owned,
        reason = "comparing owned instances is the point of the test"
    )]
    #[test]
    fn test_none_is_never_a_string() {
        // `Value::None` renders as `""` but must never equal a string, not even
        // the empty one, through any string `PartialEq` impl (all share
        // `Value::as_comparable_str`).
        //
        // (actual_eq, expected_eq, desc)
        let cases: Vec<(bool, bool, &str)> = vec![
            ("" == Value::None, false, "&str empty != None"),
            ("x" == Value::None, false, "&str non-empty != None"),
            (String::new() == Value::None, false, "String empty != None"),
            (
                Box::<str>::from("") == Value::None,
                false,
                "Box<str> empty != None",
            ),
            (Cow::Borrowed("") == Value::None, false, "Cow empty != None"),
            (
                Value::String("".into()) == Value::None,
                false,
                "Value::String != None",
            ),
            (
                Value::None == Value::String("".into()),
                false,
                "None != Value::String",
            ),
            // The ordinary string fallback still works, including empty strings.
            (
                "" == Value::String("".into()),
                true,
                "empty str == empty Value::String",
            ),
            ("5" == Value::Int(5), true, "cross-type str == int"),
            ("6" == Value::Int(5), false, "cross-type str != int"),
        ];

        for (actual, expected, desc) in cases {
            assert_eq!(actual, expected, "Failed: {desc}");
        }
    }

    #[test]
    fn test_value_as_comparable_str() {
        // `as_comparable_str` is the single source of the "None is never a
        // string" rule.
        let cases: Vec<(Value, Option<&str>, &str)> = vec![
            (Value::None, None, "None has no comparable string"),
            (
                Value::String("abc".into()),
                Some("abc"),
                "String borrows as-is",
            ),
            (Value::Int(42), Some("42"), "Int renders as decimal"),
            (
                Value::from(vec![1i64, 2]),
                None,
                "collection has no comparable string",
            ),
            (
                Value::from(vec!["a"]),
                None,
                "string collection has no comparable string",
            ),
        ];

        for (value, expected, desc) in cases {
            assert_eq!(
                value.as_comparable_str().as_deref(),
                expected,
                "Failed: {desc}"
            );
        }
    }

    #[test]
    fn test_string_ordering_not_equal_to_collection_display() {
        // A string that looks like a collection's Display output must not
        // order equal to (or against) that collection.
        let collection = Value::from(vec![1i64, 2]); // IntArray([1, 2])
        assert_eq!(
            "[1, 2]".partial_cmp(&collection),
            None,
            "string must not order vs IntArray"
        );
        assert_eq!(
            collection.partial_cmp(&Value::from("[1, 2]")),
            None,
            "IntArray must not order vs matching string"
        );
        assert_eq!(
            "[3]".partial_cmp(&collection),
            None,
            "non-matching string must not order vs IntArray"
        );
        assert_eq!(
            "[1, 2]".partial_cmp(&Value::None),
            None,
            "string must not order vs None"
        );
        // Collections must still order between themselves.
        let other = Value::from(vec![1i64, 3]);
        assert_eq!(collection.partial_cmp(&other), Some(Ordering::Less));
        // Scalar string vs scalar int still orders (existing behavior).
        assert_eq!("abc".partial_cmp(&Value::from("abd")), Some(Ordering::Less));
    }

    #[test]
    fn test_string_is_not_equal_to_collection_display() {
        // A string that happens to look like a collection's `Display` output
        // must not compare equal to that collection.
        assert_ne!(Value::String("[1, 2]".into()), Value::from(vec![1i64, 2]));
        assert!(!("[1, 2]" == Value::from(vec![1i64, 2])));
    }

    #[test]
    fn test_string_to_repr_edge_cases() {
        let test_cases = vec![
            (Value::None, ""),
            (Value::from(Vec::<&str>::new()), "[]"),
            (Value::from(Vec::<i64>::new()), "[]"),
            (Value::from(vec!["a"]), "[\"a\"]"),
            (Value::from(vec![1i64]), "[1]"),
        ];

        for (value, expected) in test_cases {
            assert_eq!(value.to_string_repr(), expected);
        }
    }

    // ==================== Serde Tests ====================

    #[test]
    #[cfg(feature = "serde")]
    fn test_serde_roundtrip() {
        let test_cases = vec![
            Value::from("hello"),
            Value::Int(42),
            Value::Uint(42),
            Value::Float(3.34),
            Value::Bool(true),
            Value::None,
            Value::from(vec!["a", "b"]),
            Value::from(vec![1i64, 2, 3]),
            Value::from(vec![1u64, 2, 3]),
            Value::from(vec![1.5, 2.5]),
            Value::from(vec![true, false]),
        ];

        for value in test_cases {
            let json = serde_json::to_string(&value).unwrap();
            let deserialized: Value = serde_json::from_str(&json).unwrap();
            assert_eq!(
                value, deserialized,
                "Serde roundtrip failed for: {:?}",
                value
            );
        }
    }

    // ==================== From Implementation Coverage ====================

    #[test]
    fn test_from_all_primitive_types() {
        // Owned primitives
        assert!(matches!(Value::from(42i8), Value::Int(42)));
        assert!(matches!(Value::from(42i16), Value::Int(42)));
        assert!(matches!(Value::from(42i32), Value::Int(42)));
        assert!(matches!(Value::from(42i64), Value::Int(42)));
        assert!(matches!(Value::from(42isize), Value::Int(42)));
        assert!(matches!(Value::from(42u8), Value::Uint(42)));
        assert!(matches!(Value::from(42u16), Value::Uint(42)));
        assert!(matches!(Value::from(42u32), Value::Uint(42)));
        assert!(matches!(Value::from(42u64), Value::Uint(42)));
        assert!(matches!(Value::from(42usize), Value::Uint(42)));
        assert!(matches!(Value::from(3.34f32), Value::Float(_)));
        assert!(matches!(Value::from(3.34f64), Value::Float(_)));
        assert!(matches!(Value::from(true), Value::Bool(true)));

        // Reference primitives
        let i: i32 = 42;
        let u: u32 = 42;
        let f: f64 = 3.34;
        let b: bool = true;
        let s: String = "hello".to_string();

        assert!(matches!(Value::from(&i), Value::Int(42)));
        assert!(matches!(Value::from(&u), Value::Uint(42)));
        assert!(matches!(Value::from(&f), Value::Float(_)));
        assert!(matches!(Value::from(&b), Value::Bool(true)));
        assert!(matches!(Value::from(&s), Value::String(_)));
    }

    #[test]
    fn test_from_vec_types() {
        // Owned Vec
        assert!(matches!(Value::from(vec![1i16, 2]), Value::IntArray(_)));
        assert!(matches!(Value::from(vec![1i8, 2]), Value::IntArray(_)));
        assert!(matches!(Value::from(vec![1u16, 2]), Value::UintArray(_)));
        assert!(matches!(Value::from(vec![1u8, 2]), Value::UintArray(_)));
        assert!(matches!(Value::from(vec![1isize, 2]), Value::IntArray(_)));
        assert!(matches!(Value::from(vec![1usize, 2]), Value::UintArray(_)));

        // Borrowed Vec
        let vi: Vec<i32> = vec![1, 2, 3];
        let vu: Vec<u32> = vec![1, 2, 3];
        let vf: Vec<f64> = vec![1.0, 2.0];
        let vb: Vec<bool> = vec![true, false];

        assert!(matches!(Value::from(&vi), Value::IntArray(_)));
        assert!(matches!(Value::from(&vu), Value::UintArray(_)));
        assert!(matches!(Value::from(&vf), Value::FloatArray(_)));
        assert!(matches!(Value::from(&vb), Value::BoolArray(_)));

        // Slices
        let si: &[i32] = &[1, 2, 3];
        let su: &[u32] = &[1, 2, 3];
        assert!(matches!(Value::from(si), Value::IntArray(_)));
        assert!(matches!(Value::from(su), Value::UintArray(_)));
    }

    #[test]
    fn test_from_hashset_types() {
        use std::collections::HashSet;

        let mut set_i16: HashSet<i16> = HashSet::new();
        set_i16.insert(1);
        set_i16.insert(2);
        assert!(matches!(Value::from(set_i16), Value::IntSet(_)));

        let mut set_u64: HashSet<u64> = HashSet::new();
        set_u64.insert(1);
        assert!(matches!(Value::from(&set_u64), Value::UintSet(_)));

        let mut set_bool: HashSet<bool> = HashSet::new();
        set_bool.insert(true);
        assert!(matches!(Value::from(set_bool), Value::BoolSet(_)));

        let mut set_str: HashSet<String> = HashSet::new();
        set_str.insert("hello".to_string());
        assert!(matches!(Value::from(set_str), Value::StringSet(_)));
    }

    // ==================== Direct Comparison Tests ====================
    //
    // Tests for PartialEq<T> and PartialOrd<T> implementations that
    // allow comparing Value with primitives without conversion.

    #[test]
    fn test_direct_str_comparison() {
        let val = Value::from("hello");

        // Only primitive == Value is implemented (not Value == primitive)
        // str == Value
        assert!("hello" == val);
        assert!("world" != val);

        // With String
        let v = String::from("hello");
        assert!(v == val);

        // Non-string Value compared with str (uses string repr)
        assert!("42" == Value::Int(42));
        assert!("true" == Value::Bool(true));
    }

    #[test]
    fn test_direct_i64_comparison() {
        let val = Value::Int(42);

        // Only primitive == Value is implemented (not Value == primitive)
        // i64 == Value
        assert!(42i64 == val);
        assert!(43i64 != val);

        // Cross-type: i64 compared with Value::Uint
        assert!(42i64 == Value::Uint(42));
        assert!(-1i64 != Value::Uint(42));

        // Cross-type: i64 compared with Value::Float
        assert!(42i64 == Value::Float(42.0));
    }

    #[test]
    fn test_direct_u64_comparison() {
        let val = Value::Uint(42);

        // Only primitive == Value is implemented (not Value == primitive)
        // u64 == Value
        assert!(42u64 == val);
        assert!(43u64 != val);

        // Cross-type: u64 compared with Value::Int
        assert!(42u64 == Value::Int(42));
        assert!(42u64 != Value::Int(-1));
    }

    #[test]
    fn test_direct_f64_comparison() {
        let val = Value::Float(3.714);

        // Only primitive == Value is implemented (not Value == primitive)
        // f64 == Value
        assert!(3.714f64 == val);
        assert!(2.71f64 != val);

        // Cross-type comparisons
        assert!(42.0f64 == Value::Int(42));
        assert!(42.0f64 == Value::Uint(42));
    }

    #[test]
    fn test_direct_bool_comparison() {
        let val_true = Value::Bool(true);
        let val_false = Value::Bool(false);

        // Only primitive == Value is implemented (not Value == primitive)
        assert!(true == val_true);
        assert!(false != val_true);
        assert!(false == val_false);

        // String "true"/"false" comparisons
        assert!(true == Value::from("true"));
        assert!(false == Value::from("false"));
    }

    #[test]
    fn test_direct_ordering_i64() {
        let val = Value::Int(42);

        // Only primitive <=> Value is implemented (not Value <=> primitive)
        assert!(41i64 < val);
        assert!(43i64 > val);
        assert!(42i64 <= val);
        assert!(42i64 >= val);

        // Reverse direction
        assert!(43i64 > val);
        assert!(41i64 < val);

        // Cross-type
        assert!(40i64 < Value::Uint(50));
        assert!(3i64 < Value::Float(3.5));
    }

    #[test]
    fn test_direct_ordering_u64() {
        let val = Value::Uint(42);

        // Only primitive <=> Value is implemented (not Value <=> primitive)
        assert!(41u64 < val);
        assert!(43u64 > val);
        assert!(42u64 <= val);
        assert!(42u64 >= val);

        // Cross-type: negative i64 always less than uint
        assert!((-1i64).partial_cmp(&Value::Uint(42)) == Some(Ordering::Less));
    }

    #[test]
    fn test_direct_ordering_f64() {
        let val = Value::Float(3.74);

        // Only primitive <=> Value is implemented (not Value <=> primitive)
        assert!(3.0f64 < val);
        assert!(4.0f64 > val);

        // Cross-type
        assert!(4.5f64 < Value::Int(5));
        assert!(3.5f64 > Value::Uint(3));
    }

    #[test]
    fn test_direct_ordering_str() {
        let val = Value::from("hello");

        // Only primitive <=> Value is implemented (not Value <=> primitive)
        assert!("apple" < val);
        assert!("zebra" > val);
        assert!("hello" <= val);
        assert!("hello" >= val);
    }

    // ==================== Cow<str> Tests ====================

    #[test]
    fn test_cow_str_from() {
        let test_cases = vec![
            (Cow::Borrowed("hello"), "hello", "borrowed variant"),
            (Cow::Owned("world".to_string()), "world", "owned variant"),
            (Cow::Borrowed(""), "", "empty borrowed"),
            (Cow::Owned(String::new()), "", "empty owned"),
        ];

        for (cow, expected, desc) in test_cases {
            let val = Value::from(cow);
            assert!(matches!(val, Value::String(_)), "Failed: {}", desc);
            assert_eq!(val, Value::from(expected), "Failed: {}", desc);
        }
    }

    #[test]
    fn test_cow_str_equality() {
        let test_cases = vec![
            // (cow, value, expected_eq, description)
            (
                Cow::Borrowed("hello"),
                Value::from("hello"),
                true,
                "borrowed cow == string",
            ),
            (
                Cow::Borrowed("hello"),
                Value::from("world"),
                false,
                "borrowed cow != different string",
            ),
            (
                Cow::Owned("hello".to_string()),
                Value::from("hello"),
                true,
                "owned cow == string",
            ),
            (
                Cow::Owned("world".to_string()),
                Value::from("hello"),
                false,
                "owned cow != different string",
            ),
            (
                Cow::Borrowed("42"),
                Value::Int(42),
                true,
                "cow '42' == int 42",
            ),
            (
                Cow::Borrowed("true"),
                Value::Bool(true),
                true,
                "cow 'true' == bool true",
            ),
            (
                Cow::Borrowed(""),
                Value::from(""),
                true,
                "empty cow == empty string",
            ),
        ];

        for (cow, value, expected, desc) in test_cases {
            assert_eq!(cow == value, expected, "Failed: {}", desc);
        }
    }

    #[test]
    fn test_cow_str_ordering() {
        let test_cases = vec![
            // (cow, value, expected_ordering, description)
            (
                Cow::Borrowed("apple"),
                Value::from("hello"),
                Some(Ordering::Less),
                "apple < hello",
            ),
            (
                Cow::Borrowed("zebra"),
                Value::from("hello"),
                Some(Ordering::Greater),
                "zebra > hello",
            ),
            (
                Cow::Borrowed("hello"),
                Value::from("hello"),
                Some(Ordering::Equal),
                "hello == hello (borrowed)",
            ),
            (
                Cow::Owned("hello".to_string()),
                Value::from("hello"),
                Some(Ordering::Equal),
                "hello == hello (owned)",
            ),
            (
                Cow::Borrowed("a"),
                Value::from("b"),
                Some(Ordering::Less),
                "a < b",
            ),
            (
                Cow::Borrowed(""),
                Value::from(""),
                Some(Ordering::Equal),
                "empty == empty",
            ),
        ];

        for (cow, value, expected, desc) in test_cases {
            assert_eq!(cow.partial_cmp(&value), expected, "Failed: {}", desc);
        }
    }
}
