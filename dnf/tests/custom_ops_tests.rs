//! Integration coverage for custom-operator evaluation through [`OpRegistry`].
//!
//! Custom registries are skipped by serde (they hold closures), so these
//! queries are evaluated before any serialization, mirroring
//! `dnf/examples/custom_operators.rs`.

#![cfg(feature = "derive")]

use dnf::{DnfEvaluable, DnfQuery, Op, OpRegistry, Value};
use std::borrow::Cow;

#[derive(DnfEvaluable)]
struct Student {
    name: String,
    age: u32,
    score: i32,
}

fn student(age: u32, score: i32) -> Student {
    Student {
        name: "Alice".to_string(),
        age,
        score,
    }
}

#[test]
fn test_registry_custom_ops_evaluate() {
    let mut registry = OpRegistry::new();
    registry.register(
        "IS_ADULT",
        true,
        |field, _| matches!(field, Value::Uint(n) if *n >= 18),
    );
    registry.register(
        "IS_PASSING",
        true,
        |field, _| matches!(field, Value::Int(n) if *n >= 60),
    );

    let query = DnfQuery::builder()
        .with_custom_ops(registry)
        .or(|c| {
            c.and("age", Op::custom("IS_ADULT"), Value::None).and(
                "score",
                Op::custom("IS_PASSING"),
                Value::None,
            )
        })
        .build();

    let cases = vec![
        // (data, expected, description)
        (student(25, 85), true, "adult with a passing score"),
        (student(17, 85), false, "minor fails the adult predicate"),
        (
            student(25, 40),
            false,
            "failing score fails the passing predicate",
        ),
    ];
    for (data, expected, desc) in cases {
        assert_eq!(query.evaluate(&data), expected, "Failed: {}", desc);
    }
}

#[test]
fn test_registry_custom_op_negation() {
    let mut registry = OpRegistry::new();
    registry.register(
        "IS_ADULT",
        true,
        |field, _| matches!(field, Value::Uint(n) if *n >= 18),
    );

    let query = DnfQuery::builder()
        .with_custom_ops(registry)
        .or(|c| c.and("age", Op::not_custom("IS_ADULT"), Value::None))
        .build();

    let cases = vec![
        (student(15, 50), true, "negated predicate matches a minor"),
        (student(25, 85), false, "negated predicate rejects an adult"),
    ];
    for (data, expected, desc) in cases {
        assert_eq!(query.evaluate(&data), expected, "Failed: {}", desc);
    }
}

#[test]
fn test_registry_custom_op_with_value_argument() {
    let mut registry = OpRegistry::new();
    registry.register("MIN_SCORE", false, |field, query_value| {
        let (Value::Int(actual), Value::Int(minimum)) = (field, query_value) else {
            return false;
        };
        actual >= minimum
    });

    let query = DnfQuery::builder()
        .with_custom_ops(registry)
        .or(|c| c.and("score", Op::custom("MIN_SCORE"), Value::Int(70)))
        .build();

    let cases = vec![
        (student(25, 85), true, "score above the threshold"),
        (student(25, 70), true, "score on the threshold"),
        (student(25, 69), false, "score below the threshold"),
    ];
    for (data, expected, desc) in cases {
        assert_eq!(query.evaluate(&data), expected, "Failed: {}", desc);
    }
}

/// Fields whose element type is a string reference: these are evaluable but used
/// to be absent from `field_value`, so custom ops silently returned `false`.
#[derive(DnfEvaluable)]
struct Tagged {
    tags: Vec<&'static str>,
    cows: Vec<Cow<'static, str>>,
    optional_cows: Option<Vec<Cow<'static, str>>>,
    boxed: Vec<Box<str>>,
}

fn tagged() -> Tagged {
    Tagged {
        tags: vec!["rust", "dnf"],
        cows: vec![Cow::Borrowed("alpha"), Cow::Owned("beta".to_string())],
        optional_cows: Some(vec![Cow::Borrowed("gamma")]),
        boxed: vec![Box::from("delta")],
    }
}

#[test]
fn test_field_value_exposes_string_collections() {
    let data = tagged();
    let cases = vec![
        ("tags", Value::from(vec!["rust", "dnf"]), "Vec<&str>"),
        ("cows", Value::from(vec!["alpha", "beta"]), "Vec<Cow<str>>"),
        (
            "optional_cows",
            Value::from(vec!["gamma"]),
            "Option<Vec<Cow<str>>>",
        ),
        ("boxed", Value::from(vec!["delta"]), "Vec<Box<str>>"),
    ];

    for (field, expected, desc) in cases {
        assert_eq!(
            data.field_value(field),
            Some(expected),
            "field_value missing for {desc}"
        );
    }
}

#[test]
fn test_custom_op_receives_string_collection_field() {
    let mut registry = OpRegistry::new();
    registry.register("HAS_TAG", false, |field, needle| {
        let (Value::StringArray(items), Value::String(needle)) = (field, needle) else {
            return false;
        };
        items.iter().any(|item| item.as_ref() == needle.as_ref())
    });

    let query = DnfQuery::builder()
        .with_custom_ops(registry)
        .or(|c| c.and("cows", Op::custom("HAS_TAG"), "beta"))
        .build();

    let cases = vec![
        (tagged(), true, "present tag"),
        (
            Tagged {
                cows: vec![Cow::Borrowed("alpha")],
                ..tagged()
            },
            false,
            "absent tag",
        ),
    ];
    for (data, expected, desc) in cases {
        assert_eq!(query.evaluate(&data), expected, "Failed: {}", desc);
    }
}
