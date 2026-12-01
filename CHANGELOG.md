# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## 0.2.4 - 2026-12-01

### Added

- `FloatArray` in `ALL OF` / `ANY OF`.
- `Eq` + `Hash` for `Op`, `BaseOperator`, `ComparisonOrdering`.
- `Op::with_inverse`.
- `DnfError::MissingMapTarget` for a map field queried without a map target.
- `Validated<T>` wrapper returned by `validate()`; `QueryBuilder::validate` and `DnfQuery::validate` now return it.
- `DnfValue` and `ConjunctionBuilder` re-exported at the crate root.

### Changed

- `validate()` is terminal: `Validated<QueryBuilder>` only exposes `build`, so conditions cannot be added after validation.
- Numeric equality/ordering is exact IEEE; `int`/`float` exact above 2^53.
- `f32` fields compare in `f32` precision.
- `CONTAINS` / `STARTS WITH` / `ENDS WITH` accept cross-type scalar operands.
- Empty conjunctions are kept and evaluate to `true`.
- `Value::*Set` `Display` sorts elements for deterministic output.
- MSRV 1.85, checked in CI.
- Fewer allocations in membership ops, the tokenizer, and nested-collection eval.

### Removed

- `<` `>` `<=` `>=` `==` on collection fields; comparison operators reject collections.
- `DnfError::InvalidOp`.

### Fixed

- `BETWEEN` float bounds: ceil lower, floor upper; `NaN` bound inapplicable; infinite bounds saturate.
- Whole floats display with a decimal point (`100.0`).
- `null` is never a string; string ops return false for `None`/`null` across `String`, `Box<str>`, `Cow<str>`.
- A string no longer equals or orders against a collection's bracketed display.
- Parser rejects non-finite/underflowing floats, falls back to `f64` on `u64` overflow for numeric fields, rejects lossy mixed arrays.
- Derive validates nested field paths and attributes after `key = value`; nested-collection negation fixed.
- Derive reports a spanned compile error instead of panicking on a malformed `#[dnf(iter = "...")]`.
- Custom operators receive `Vec<&str>`, `Vec<Cow<str>>`, `Vec<Box<str>>`, and the matching `HashSet` types through `field_value`.
- Parser reports the backslash's byte offset for `InvalidEscape`.
- Parser reports `InvalidNumber` for Unicode identifier typos (`18é`, `18абв`) like `18abc`.
- Incomplete multi-word operators (`name NOT`, `name STARTS`, …) report EOF.
- Tokenizer skips all Unicode whitespace, matching `skip_whitespace`.

## 0.2.3 - 2026-10-05

### Changed

- Type checking is category-based (numeric / string / boolean); cross-type coercion is deferred to evaluation (`age > -5` on a `u32` field parses).
- `BETWEEN` goes through the general array path: bounds are checked by element category, and a non-two-element range errors at parse time. Removed the `unreachable!()` arms.
- Number grammar now accepts exponents: `-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?`.
- Recognize more string/`Option` forms: `Box<str>`, `Cow<str>`, `std::string::String`, `core::primitive::str`, `std::option::Option<T>`.
- Custom operators take precedence over built-in keywords; `NOT <custom>` and value-less custom operators parse and round-trip.

### Fixed

- Scalar `IN` / `ANY OF` / `ALL OF` now perform real membership testing (previously always false).
- `null` is no longer equal to `""`; `CONTAINS` / `STARTS WITH` / `ENDS WITH` return false for a `null` operand.
- Ordering comparisons against a `NaN` field value return false.
- A category mismatch (`count == "x"` on a numeric field) errors at parse time with `TypeMismatch`.
- Malformed numbers (`+5`, `1.`, `18abc`, `5_000`, `1e`, `1e+`) error at lex time as `InvalidNumber` at the offending byte.
- Parser errors carry accurate byte offsets for multi-byte input.

## [0.2.2] - 2026-07-20

### Added

- `DnfQuery::parse::<T>(query)` for string parsing; `QueryBuilder::from_query` now delegates to it.
- `LICENSE-MIT` and `LICENSE-APACHE` files so published crates ship their license text.

### Fixed

- Parser errors no longer panic on non-ASCII queries (snippet now slices on char boundaries).
- Unregistered inverse custom operators (e.g. a typo'd `Op::not_custom`) no longer match every target.
- Mixed-sign and int/float arrays now parse (`[-5, 0, 5]`, `[1, 2.5]`) via numeric promotion.

### Changed

- `ANY OF` / `ALL OF` over strings allocate once per option instead of per (field, option) pair (`eval_vec_any_of` ~65 ns → ~27 ns).
- Pinned `dnf-derive` to `=0.2.2`; trimmed a trailing space from the SPDX `license` string.
- Simplify custom op logic (be same with defaults)

## [0.2.1] - 2026-05-26

### Added

- `MAX_SAFE_INTEGER_FOR_FLOAT` constant (`2^53`) — re-exported at the crate root and referenced by the `Int`/`Uint` ↔ `Float` comparison docs as the precision-loss boundary.
- Benchmark coverage for custom operators, map-field queries (`@keys` / `@values`), and the string-query parser; duplicate benches removed.

### Changed

- `DnfQuery`'s `PartialEq` now also compares the set of registered custom-operator names, not just the conjunctions. Two queries with different custom-op registrations are no longer treated as equal even when their conjunctions match.
- Parser rejects numeric literals containing more than one decimal point (e.g. `1.2.3`) with `DnfError::InvalidNumber` instead of accepting them silently.
- Internal refactors with no public-API impact: tokenizer keyword-reading helpers, parser numeric-literal helper, derive-macro restructuring, `OpRegistry` storage compaction, deduplicated `DnfQuery::merge` / `QueryBuilder::or_query` and `DnfQuery::validate` / `QueryBuilder::validate` paths.

## [0.2.0] - 2026-04-29

### Added

- `thiserror = "2"` dependency in `dnf` for `Display` and `std::error::Error` derivation.
- `FieldInfo::new` and `FieldInfo::with_kind` constructors, plus `name()` / `field_type()` / `kind()` accessors.

### Changed

- `DnfEvaluable::get_field_value` renamed to `field_value`. Every manual trait impl must be updated.
- `FieldInfo` fields (`name`, `field_type`, `kind`) privatized.
- `DnfError::UnknownField.position` widened from `usize` to `Option<usize>` so non-parser call sites can omit a source position.
- `DnfError` and `FieldKind` are now `#[non_exhaustive]`.
- Repository-wide doc-comment overhaul to follow RFC 1574 / Rust standard library conventions

### Removed

- `ParseError` — folded into `DnfError`.
- `DnfError::FieldNotFound` variant — `UnknownField` is now the single not-found variant for both parse-time and evaluation-time errors.

## [0.1.0] - 2026-04-15

### Added

- Initial release
- DNF query builder API with fluent interface
- `DnfQuery`, `Conjunction`, and `Condition` types
- `#[derive(DnfEvaluable)]` proc macro for automatic trait implementation
- Support for operators: `==`, `!=`, `>`, `<`, `>=`, `<=`, `CONTAINS`, `STARTS WITH`, `ENDS WITH`, `ALL OF`, `ANY OF`
- `Value` type with variants: `Int`, `Uint`, `Float`, `Bool`, `String`, and array types
- Cross-type numeric comparisons
- `Vec<T>` and `HashSet<T>` field support with zero-copy iteration
- `Option<T>` field support
- Nested struct queries via `#[dnf(nested)]` attribute
- Field renaming via `#[dnf(rename = "...")]`
- Field skipping via `#[dnf(skip)]`
- Optional `parser` feature for string query parsing
- Optional `serde` feature for serialization support
