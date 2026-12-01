//! Integration coverage for cross-type numeric ordering above 2^53.
//!
//! `impl_cmp_int_f64!` orders integers against floats exactly instead of
//! casting the integer to `f64` (which would collapse `2^53 + 1` onto
//! `2^53`). These tests pin that behaviour through the public evaluate path.

#![cfg(feature = "derive")]

use dnf::{DnfEvaluable, DnfQuery, Op, Value, MAX_SAFE_INTEGER_FOR_FLOAT};

#[derive(DnfEvaluable)]
struct NumericRecord {
    safe_i64: i64,
    big_i64: i64,
    big_u64: u64,
    big_f64: f64,
}

fn matches<T: DnfEvaluable>(data: &T, field: &str, op: Op, value: Value) -> bool {
    DnfQuery::builder()
        .or(|c| c.and(field.to_string(), op, value))
        .build()
        .evaluate(data)
}

#[test]
fn test_cross_type_numerics_above_two_pow_53() {
    let safe = MAX_SAFE_INTEGER_FOR_FLOAT; // 2^53, exactly representable
    let record = NumericRecord {
        safe_i64: safe,
        big_i64: safe + 1,
        big_u64: safe as u64 + 1,
        big_f64: safe as f64 + 2.0, // 2^53 + 2, exactly representable
    };

    let rounded = (safe + 1) as f64; // rounds back down to 2^53
    let cases = vec![
        // (field, op, value, expected, description)
        (
            "safe_i64",
            Op::EQ,
            Value::Float(safe as f64),
            true,
            "2^53 integer equals the same float",
        ),
        (
            "safe_i64",
            Op::EQ,
            Value::Int(safe),
            true,
            "2^53 integer equals the same integer",
        ),
        (
            "big_i64",
            Op::GT,
            Value::Float(safe as f64),
            true,
            "i64 above 2^53 orders greater than the truncated float",
        ),
        (
            "big_i64",
            Op::EQ,
            Value::Float(safe as f64),
            false,
            "i64 above 2^53 is not equal to the truncated float",
        ),
        (
            "big_i64",
            Op::GT,
            Value::Float(rounded),
            true,
            "naive float cast would have collapsed the +1",
        ),
        (
            "big_i64",
            Op::EQ,
            Value::Float(rounded),
            false,
            "naive float cast must not compare equal",
        ),
        (
            "big_i64",
            Op::LT,
            Value::Float(safe as f64 + 2.0),
            true,
            "i64 above 2^53 orders below 2^53 + 2",
        ),
        (
            "big_u64",
            Op::GT,
            Value::Float(safe as f64),
            true,
            "u64 above 2^53 orders greater than the truncated float",
        ),
        (
            "big_u64",
            Op::EQ,
            Value::Float(safe as f64),
            false,
            "u64 above 2^53 is not equal to the truncated float",
        ),
        (
            "big_u64",
            Op::LT,
            Value::Float(safe as f64 + 2.0),
            true,
            "u64 above 2^53 orders below 2^53 + 2",
        ),
        (
            "big_f64",
            Op::GT,
            Value::Int(safe + 1),
            true,
            "float above 2^53 orders greater than the exact integer",
        ),
        (
            "big_f64",
            Op::EQ,
            Value::Int(safe + 1),
            false,
            "float above 2^53 is not equal to the exact integer",
        ),
        (
            "big_f64",
            Op::LT,
            Value::Uint(safe as u64 + 3),
            true,
            "float above 2^53 orders below a larger exact integer",
        ),
    ];

    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            matches(&record, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}
