#![cfg(feature = "derive")]

use dnf::{DnfError, DnfEvaluable, DnfQuery, Op};

#[derive(DnfEvaluable)]
struct User {
    age: u32,
    name: String,
    active: bool,
}

fn user() -> User {
    User {
        age: 25,
        name: "Alice".to_string(),
        active: true,
    }
}

#[test]
fn test_conjunction_builder_and_accumulates_conditions() {
    let query = DnfQuery::builder()
        .or(|c| {
            c.and("age", Op::GT, 18)
                .and("name", Op::EQ, "Alice")
                .and("active", Op::EQ, true)
        })
        .build();

    assert_eq!(query.len(), 1, "one OR clause expected");
    assert_eq!(query.condition_count(), 3, "three AND conditions expected");
    assert!(query.evaluate(&user()));
}

#[test]
fn test_query_builder_or_adds_conjunctions() {
    let query = DnfQuery::builder()
        .or(|c| c.and("age", Op::GT, 100))
        .or(|c| c.and("name", Op::EQ, "Alice"))
        .build();

    assert_eq!(query.len(), 2, "two OR clauses expected");
    assert!(
        query.evaluate(&user()),
        "the second conjunction should match"
    );
}

#[test]
fn test_query_builder_display() {
    let query = DnfQuery::builder()
        .or(|c| c.and("age", Op::GT, 18).and("active", Op::EQ, true))
        .or(|c| c.and("name", Op::EQ, "Bob"))
        .build();

    assert_eq!(
        query.to_string(),
        r#"(age > 18 AND active == true) OR (name == "Bob")"#
    );
}

#[test]
fn test_query_builder_validate_accepts_known_fields() {
    let result = DnfQuery::builder()
        .or(|c| c.and("age", Op::GT, 18).and("name", Op::EQ, "Alice"))
        .validate::<User>();

    assert!(result.is_ok(), "known fields should validate");
}

#[test]
fn test_query_builder_validate_rejects_unknown_field() {
    let result = DnfQuery::builder()
        .or(|c| c.and("unknown", Op::EQ, "value"))
        .validate::<User>();

    assert!(
        matches!(result, Err(DnfError::UnknownField { .. })),
        "unknown fields should be rejected, got {result:?}"
    );
}
