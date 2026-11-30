//! Full-query serde round-trip covering every [`Value`] variant.

#![cfg(feature = "serde")]

use dnf::{DnfQuery, Op, Value};

fn all_values() -> Vec<Value> {
    vec![
        Value::from("text"),
        Value::Int(-7),
        Value::Uint(7),
        Value::Float(1.5),
        Value::Bool(true),
        Value::None,
        Value::from(vec!["a", "b"]),
        Value::from(vec![1_i64, 2]),
        Value::from(vec![1_u64, 2]),
        Value::from(vec![1.5_f64, 2.5]),
        Value::from(vec![true, false]),
        Value::string_set(["a", "b"]),
        Value::int_set([1, 2]),
        Value::uint_set([1_u64, 2]),
        Value::bool_set([true, false]),
        Value::at_key("k", Value::from("v")),
        Value::keys("k"),
        Value::values("v"),
    ]
}

#[test]
fn test_query_serde_round_trip_all_value_variants() {
    let values = all_values();
    assert_eq!(values.len(), 18, "every Value variant must be covered");

    let query = DnfQuery::builder()
        .or(|mut conjunction| {
            for (index, value) in values.into_iter().enumerate() {
                conjunction = conjunction.and(format!("field_{index}"), Op::EQ, value);
            }
            conjunction
        })
        .build();

    assert_eq!(query.condition_count(), 18);

    let json = serde_json::to_string(&query).expect("query should serialize");
    let round_tripped: DnfQuery = serde_json::from_str(&json).expect("query should deserialize");

    assert_eq!(round_tripped, query);
    assert_eq!(round_tripped.condition_count(), 18);
}
