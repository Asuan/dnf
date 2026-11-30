# DNF

A Rust library for building and evaluating [DNF (Disjunctive Normal Form)](https://en.wikipedia.org/wiki/Disjunctive_normal_form) queries — basically OR-ed ANDs.

```
(age > 18 AND country == "US") OR (premium == true)
```

## Why DNF?

- **Type-safe**: derive macros generate the boilerplate
- **Fast**: iterator-based evaluation with no collection cloning
- **Flexible**: rich operators, custom logic, nested structs
- **Portable**: serialize queries with serde, parse from strings

## Quick Start

String parsing requires the `parser` feature (`dnf = { version = "0.2", features = ["parser"] }`):

```rust
use dnf::QueryBuilder;

let query = QueryBuilder::from_query::<User>("age > 18")?;
```

or via code

```rust
use dnf::{DnfEvaluable, DnfQuery, Op};

#[derive(DnfEvaluable)]
struct User { name: String, age: u32, premium: bool }

let query = DnfQuery::builder()
    .or(|c| c.and("age", Op::GTE, 18))
    .or(|c| c.and("premium", Op::EQ, true))
    .build();

let user = User { name: "Alice".into(), age: 25, premium: false };
assert!(query.evaluate(&user));
```

## Validation

The builder API doesn't check field names at compile time. Use `validate()` to catch typos
before building — validation is terminal, so nothing can be added after it:

```rust
let query = DnfQuery::builder()
    .or(|c| c.and("agee", Op::GT, 18))  // typo!
    .validate::<User>()?                 // catches it here
    .build();
```

Or use the parser (requires the `parser` feature) — it validates field names as it parses:

## Features

```toml
[dependencies]
dnf = "0.2.3"                                       # derive only
dnf = { version = "0.2.3", features = ["serde"] }   # + serialization
dnf = { version = "0.2.3", features = ["parser"] }  # + string parsing
```

| Feature | What it does |
|---------|--------------|
| `derive` | `#[derive(DnfEvaluable)]` macro (default) |
| `serde` | Serialization support (custom-operator registries are not serialized) |
| `parser` | Parse queries from strings |

Minimum supported Rust version: **1.80**.

## Supported Types

| Category | Types |
|----------|-------|
| Integers | `i8`–`i64`, `isize`, `u8`–`u64`, `usize` |
| Floats | `f32`, `f64` |
| Strings | `String`, `Box<str>`, `Cow<str>` |
| Other | `bool` |
| Collections | `Vec<T>`, `HashSet<T>` |
| Maps | `HashMap<String, V>`, `BTreeMap<String, V>` |
| Wrappers | `Option<T>` |
| Nested | Structs with `#[dnf(nested)]` |

## Operators

| Category | Operators |
|----------|-----------|
| Comparison | `==` `!=` `>` `<` `>=` `<=` |
| String | `CONTAINS` `STARTS WITH` `ENDS WITH` (+ NOT variants) |
| Collection | `IN` `ALL OF` (+ NOT variants) |
| Range | `BETWEEN [min, max]` |
| Custom | `Op::custom("NAME")` |

The builder uses `Op::ANY_OF` / `Op::NOT_ANY_OF`; in query strings these are written `IN` / `NOT IN`.

Semantics depend on the field's shape:

| Operator | Scalar field | Collection field | Map field |
|---|---|---|---|
| `==` / `!=` | value equality | exact match, only for a one-element collection | `Value::at_key` compares the entry at that key |
| `>` `<` `>=` `<=` | ordering | not supported | not supported |
| `CONTAINS` | substring match | exact element membership | key/value membership via `@keys` / `@values` |
| `STARTS WITH` / `ENDS WITH` | prefix / suffix match | not supported | not supported |
| `IN` (`ANY OF`) | value is one of the options | any element is one of the options | — |
| `ALL OF` | value equals the single option | every option is present as an element | — |
| `BETWEEN [min, max]` | inclusive range | not supported | not supported |
| `Op::custom(NAME)` | registry predicate on the field value | registry predicate on the whole field | — |

## Collections & Range

```rust
use dnf::{DnfEvaluable, DnfQuery, Op, Value};

#[derive(DnfEvaluable)]
struct Product { tags: Vec<String>, score: f64 }

let q = DnfQuery::builder()
    .or(|c| c.and("tags", Op::CONTAINS, "rust"))
    .or(|c| c.and("score", Op::BETWEEN, vec![60.0, 100.0]))
    .build();
```

## Nested Structs

```rust
#[derive(DnfEvaluable)]
struct Address { city: String }

#[derive(DnfEvaluable)]
struct User {
    #[dnf(nested)]        // required for single struct
    address: Address,
    offices: Vec<Address>, // auto-detected
}

// Query: "address.city" or "offices.city"
```

## Map Fields

`HashMap` / `BTreeMap` fields use map-target wrappers on the value side:

```rust
#[derive(DnfEvaluable)]
struct Document { tags: HashMap<String, String> }

let q = DnfQuery::builder()
    .or(|c| c.and("tags", Op::CONTAINS, Value::keys("author")))      // has key "author"
    .or(|c| c.and("tags", Op::EQ, Value::at_key("status", "live")))  // tags["status"] == "live"
    .build();
```

Constructors: `Value::at_key(k, v)`, `Value::keys(v)`, `Value::values(v)`.

## Custom Field Types

The derive only handles built-in types. For wrappers like `struct Score(u32)`:

1. `impl From<&Score> for Value`
2. Manually `impl DnfEvaluable` (or use `#[dnf(nested)]` if `Score` already implements it)

## Custom Operators

```rust
let q = DnfQuery::builder()
    .with_custom_op("IS_ADULT", true, |field, _| {
        matches!(field, Value::Uint(n) if *n >= 18)
    })
    .or(|c| c.and("age", Op::custom("IS_ADULT"), Value::None))
    .build();
```

## Use Cases

- **Search filters**: let users build complex queries
- **Access control**: evaluate permission rules
- **Rule engines**: serialize business logic
- **Feature flags**: target users with complex conditions

## Examples

Runnable examples covering derive, parser, custom operators, collections,
serialization, and `HashMap` fields live in the [`dnf/examples/`](https://github.com/Asuan/dnf/tree/master/dnf/examples)
directory of the repository.

## License

MIT OR Apache-2.0
