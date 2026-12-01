//! End-to-end semantics coverage for the `NOT_*` operator family.
//!
//! Existing parser tests assert only the error variant, not the evaluation
//! result; these tests pin the actual semantics through the parser + derive
//! path, including inclusive-range bounds and empty-pattern edge cases.

#![cfg(all(feature = "derive", feature = "parser"))]

use dnf::{DnfEvaluable, DnfQuery};

#[derive(DnfEvaluable, Debug)]
struct Record {
    name: String,
    city: String,
    age: u32,
}

fn record(name: &str, city: &str, age: u32) -> Record {
    Record {
        name: name.to_string(),
        city: city.to_string(),
        age,
    }
}

#[test]
fn test_not_between_semantics() {
    // (query, age, expected, description) — BETWEEN bounds are inclusive.
    let cases = vec![
        (
            "age NOT BETWEEN [18, 65]",
            30,
            false,
            "inside range → false",
        ),
        (
            "age NOT BETWEEN [18, 65]",
            18,
            false,
            "lower bound inclusive → false",
        ),
        (
            "age NOT BETWEEN [18, 65]",
            65,
            false,
            "upper bound inclusive → false",
        ),
        ("age NOT BETWEEN [18, 65]", 17, true, "below range → true"),
        ("age NOT BETWEEN [18, 65]", 66, true, "above range → true"),
        (
            "age NOT BETWEEN [18, 18]",
            18,
            false,
            "single-point range: 18 → false",
        ),
        (
            "age NOT BETWEEN [18, 18]",
            17,
            true,
            "single-point range: 17 → true",
        ),
    ];

    for (query_str, age, expected, desc) in cases {
        let rec = record("alice", "berlin", age);
        let query = DnfQuery::parse::<Record>(query_str)
            .unwrap_or_else(|e| panic!("'{}' should parse: {:?}", query_str, e));
        assert_eq!(query.evaluate(&rec), expected, "Failed: {}", desc);
    }
}

#[test]
fn test_not_starts_with_semantics() {
    // (query, expected, description) — name is "Alice" (capital A), matching is case-sensitive.
    let cases = vec![
        (
            "name NOT STARTS WITH \"A\"",
            false,
            "\"Alice\" starts with \"A\" → false",
        ),
        (
            "name NOT STARTS WITH \"a\"",
            true,
            "case-sensitive: \"Alice\" does NOT start with \"a\" → true",
        ),
        ("name NOT STARTS WITH \"z\"", true, "no prefix → true"),
        (
            "name NOT STARTS WITH \"\"",
            false,
            "empty pattern: everything starts with it → false",
        ),
    ];

    let rec = record("Alice", "berlin", 30);

    for (query_str, expected, desc) in cases {
        let query = DnfQuery::parse::<Record>(query_str)
            .unwrap_or_else(|e| panic!("'{}' should parse: {:?}", query_str, e));
        assert_eq!(query.evaluate(&rec), expected, "Failed: {}", desc);
    }
}

#[test]
fn test_not_ends_with_semantics() {
    // (query, expected, description) — name is "Alice".
    let cases = vec![
        (
            "name NOT ENDS WITH \"e\"",
            false,
            "\"Alice\" ends with \"e\" → false",
        ),
        ("name NOT ENDS WITH \"z\"", true, "no suffix → true"),
        (
            "name NOT ENDS WITH \"\"",
            false,
            "empty pattern: everything ends with it → false",
        ),
    ];

    let rec = record("Alice", "berlin", 30);

    for (query_str, expected, desc) in cases {
        let query = DnfQuery::parse::<Record>(query_str)
            .unwrap_or_else(|e| panic!("'{}' should parse: {:?}", query_str, e));
        assert_eq!(query.evaluate(&rec), expected, "Failed: {}", desc);
    }
}

#[test]
fn test_not_any_of_semantics() {
    // (query, expected, description) — city is "Berlin", age is 30.
    let cases = vec![
        (
            r#"city NOT IN ["Paris", "London"]"#,
            true,
            "city unlisted → true",
        ),
        (
            r#"city NOT IN ["Berlin", "Paris"]"#,
            false,
            "city listed → false",
        ),
        ("age NOT IN [1, 2, 3]", true, "age unlisted → true"),
        ("age NOT IN [18, 30]", false, "age listed → false"),
    ];

    let rec = record("a", "Berlin", 30);

    for (query_str, expected, desc) in cases {
        let query = DnfQuery::parse::<Record>(query_str)
            .unwrap_or_else(|e| panic!("'{}' should parse: {:?}", query_str, e));
        assert_eq!(query.evaluate(&rec), expected, "Failed: {}", desc);
    }
}
