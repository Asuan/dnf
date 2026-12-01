// `dnf` is built without its default features, so the `DnfEvaluable` derive
// macro is not re-exported by it; the macro comes from the crate under test and
// the trait (and everything else) comes from `dnf`. Reference the macro by a
// fully-qualified path so this file compiles whether or not the workspace's
// unified feature set enables `dnf/derive`.
use dnf::{DnfEvaluable, DnfQuery, Op, Value};
use std::collections::HashSet;

/// Single field condition test helper
fn test_field_condition<T: DnfEvaluable>(data: &T, field: &str, op: Op, value: Value) -> bool {
    let query = DnfQuery::builder()
        .or(|c| c.and(field.to_string(), op, value))
        .build();
    query.evaluate(data)
}

#[derive(dnf_derive::DnfEvaluable)]
struct User {
    age: u32,
    name: String,
    active: bool,
    score: f64,
}

#[test]
fn test_derive_basic_fields() {
    let user = User {
        age: 25,
        name: "Alice".to_string(),
        active: true,
        score: 95.5,
    };

    let test_cases = vec![
        ("age", Op::GT, Value::from(18), true),
        ("name", Op::EQ, Value::from("Alice"), true),
        ("active", Op::EQ, Value::from(true), true),
        ("score", Op::GTE, Value::from(90.0), true),
    ];

    for (field, op, value, expected) in test_cases {
        assert_eq!(
            test_field_condition(&user, field, op, value),
            expected,
            "Failed for field: {}",
            field
        );
    }
}

#[test]
fn test_derive_string_operations() {
    let user = User {
        age: 25,
        name: "Alice Johnson".to_string(),
        active: true,
        score: 95.5,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "name",
            Op::CONTAINS,
            Value::from("Johnson"),
            true,
            "name contains 'Johnson'",
        ),
        (
            "name",
            Op::STARTS_WITH,
            Value::from("Alice"),
            true,
            "name starts with 'Alice'",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_derive_complex_query() {
    let user = User {
        age: 25,
        name: "Alice".to_string(),
        active: false,
        score: 95.5,
    };

    let query = DnfQuery::builder()
        .or(|c| c.and("age", Op::GT, 18).and("active", Op::EQ, true))
        .or(|c| c.and("score", Op::GTE, 90.0))
        .build();

    assert!(query.evaluate(&user));
}

#[derive(dnf_derive::DnfEvaluable)]
struct Product {
    #[dnf(rename = "product_id")]
    id: u64,

    name: String,

    #[dnf(skip)]
    #[allow(dead_code)]
    internal_code: String,

    price: f32,
}

#[test]
fn test_derive_rename_attribute() {
    let product = Product {
        id: 12345,
        name: "Widget".to_string(),
        internal_code: "INTERNAL-123".to_string(),
        price: 99.99,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "product_id",
            Op::EQ,
            Value::from(12345_u64),
            true,
            "renamed field is accessible",
        ),
        (
            "id",
            Op::EQ,
            Value::from(12345_u64),
            false,
            "original name is not accessible",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&product, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_derive_skip_attribute() {
    let product = Product {
        id: 12345,
        name: "Widget".to_string(),
        internal_code: "INTERNAL-123".to_string(),
        price: 99.99,
    };

    // Skipped field not accessible
    assert!(!test_field_condition(
        &product,
        "internal_code",
        Op::EQ,
        Value::from("INTERNAL-123")
    ));
}

#[derive(dnf_derive::DnfEvaluable)]
struct AttributeOrdering {
    // `skip` after a `key = value` entry must still be honored.
    #[dnf(rename = "secret_name", skip)]
    #[allow(dead_code)]
    secret: String,

    // `rename` after a `key = value` entry must still be applied.
    #[dnf(iter = "iter", rename = "labels")]
    tags: Vec<String>,
}

#[test]
fn test_derive_attributes_after_value_entries() {
    let data = AttributeOrdering {
        secret: "hidden".to_string(),
        tags: vec!["a".to_string()],
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "secret_name",
            Op::EQ,
            Value::from("hidden"),
            false,
            "skip is honored after rename",
        ),
        (
            "labels",
            Op::EQ,
            Value::from("a"),
            true,
            "rename is applied after iter",
        ),
        (
            "tags",
            Op::EQ,
            Value::from("a"),
            false,
            "original field name is not accessible",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable)]
struct OptionalFields {
    name: String,
    age: Option<u32>,
    email: Option<String>,
    score: Option<f64>,
    verified: Option<bool>,
}

#[test]
fn test_derive_option_fields() {
    let user1 = OptionalFields {
        name: "Alice".to_string(),
        age: Some(25),
        email: Some("alice@example.com".to_string()),
        score: Some(95.5),
        verified: Some(true),
    };

    let user2 = OptionalFields {
        name: "Bob".to_string(),
        age: None,
        email: None,
        score: None,
        verified: None,
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (
            &user1,
            "age",
            Op::GT,
            Value::from(18),
            true,
            "Some age greater than threshold",
        ),
        (
            &user2,
            "age",
            Op::EQ,
            Value::None,
            true,
            "None age equals Value::None",
        ),
    ];
    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable)]
struct AllNumericTypes {
    u8_field: u8,
    u16_field: u16,
    u32_field: u32,
    u64_field: u64,
    i8_field: i8,
    i16_field: i16,
    i32_field: i32,
    i64_field: i64,
    f32_field: f32,
    f64_field: f64,
}

#[test]
fn test_derive_all_numeric_types() {
    let data = AllNumericTypes {
        u8_field: 255,
        u16_field: 65535,
        u32_field: 1000,
        u64_field: 100000,
        i8_field: -128,
        i16_field: -32768,
        i32_field: -1000,
        i64_field: -100000,
        f32_field: 3.11,
        f64_field: 2.118,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "u32_field",
            Op::EQ,
            Value::from(1000_u32),
            true,
            "u32 equality",
        ),
        (
            "i32_field",
            Op::LT,
            Value::from(0),
            true,
            "negative i32 less than zero",
        ),
        (
            "f64_field",
            Op::GT,
            Value::from(2.0),
            true,
            "f64 greater than threshold",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_fields_method() {
    // Test basic fields
    let fields: Vec<_> = User::fields().collect();
    assert_eq!(fields.len(), 4);

    // Field names test
    let field_names: Vec<&str> = fields.iter().map(|f| f.name()).collect();
    let expected_fields = [
        ("age", true, "age present"),
        ("name", true, "name present"),
        ("active", true, "active present"),
        ("score", true, "score present"),
    ];
    for (field, present, desc) in expected_fields {
        assert_eq!(field_names.contains(&field), present, "User: {}", desc);
    }

    // Field types test
    let age_field = fields.iter().find(|f| f.name() == "age").unwrap();
    assert_eq!(age_field.field_type(), "u32");

    let name_field = fields.iter().find(|f| f.name() == "name").unwrap();
    assert_eq!(name_field.field_type(), "String");
}

#[test]
fn test_fields_with_attributes() {
    let fields: Vec<_> = Product::fields().collect();

    // Fields count (internal_code is skipped)
    assert_eq!(fields.len(), 3);

    // Field names test
    let field_names: Vec<&str> = fields.iter().map(|f| f.name()).collect();
    let expected_fields = [
        ("product_id", true, "renamed field accessible"),
        ("name", true, "name present"),
        ("price", true, "price present"),
        ("id", false, "original name absent"),
        ("internal_code", false, "skipped field absent"),
    ];
    for (field, present, desc) in expected_fields {
        assert_eq!(field_names.contains(&field), present, "Product: {}", desc);
    }
}

// ==================== Nested Fields ====================

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct PersonName {
    first: String,
    last: String,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct ContactInfo {
    email: String,
    phone: Option<String>,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Person {
    id: u64,
    #[dnf(nested)]
    name: PersonName,
    #[dnf(nested)]
    contact: ContactInfo,
    age: u32,
}

#[test]
fn test_nested_field_operations() {
    // Person with phone (Some)
    let person_with_phone = Person {
        id: 1,
        name: PersonName {
            first: "John".to_string(),
            last: "Doe".to_string(),
        },
        contact: ContactInfo {
            email: "john@example.com".to_string(),
            phone: Some("555-1234".to_string()),
        },
        age: 30,
    };

    // None phone test
    let person_no_phone = Person {
        id: 2,
        name: PersonName {
            first: "Alice".to_string(),
            last: "Johnson".to_string(),
        },
        contact: ContactInfo {
            email: "alice@company.com".to_string(),
            phone: None,
        },
        age: 25,
    };

    let test_cases: Vec<(&Person, &str, Op, Value, bool, &str)> = vec![
        (
            &person_with_phone,
            "age",
            Op::EQ,
            Value::from(30),
            true,
            "age equals 30",
        ),
        (
            &person_with_phone,
            "name.first",
            Op::EQ,
            Value::from("John"),
            true,
            "name.first equals John",
        ),
        (
            &person_with_phone,
            "name.last",
            Op::EQ,
            Value::from("Doe"),
            true,
            "name.last equals Doe",
        ),
        (
            &person_with_phone,
            "contact.email",
            Op::CONTAINS,
            Value::from("example.com"),
            true,
            "contact.email contains example.com",
        ),
        (
            &person_with_phone,
            "contact.phone",
            Op::EQ,
            Value::from("555-1234"),
            true,
            "contact.phone equals Some value",
        ),
        (
            &person_no_phone,
            "contact.phone",
            Op::EQ,
            Value::None,
            true,
            "contact.phone equals None",
        ),
        (
            &person_no_phone,
            "name.first",
            Op::STARTS_WITH,
            Value::from("Ali"),
            true,
            "name.first starts with Ali",
        ),
        (
            &person_no_phone,
            "name.last",
            Op::ENDS_WITH,
            Value::from("son"),
            true,
            "name.last ends with son",
        ),
    ];

    for (person, field, op, value, expected, desc) in test_cases {
        assert_eq!(
            test_field_condition(person, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    let person_bob = Person {
        id: 42,
        name: PersonName {
            first: "Bob".to_string(),
            last: "Smith".to_string(),
        },
        contact: ContactInfo {
            email: "bob@work.com".to_string(),
            phone: Some("555-9999".to_string()),
        },
        age: 35,
    };

    let query = DnfQuery::builder()
        .or(|c| c.and("age", Op::GT, 30).and("name.first", Op::EQ, "Bob"))
        .or(|c| c.and("contact.email", Op::CONTAINS, "work"))
        .build();

    assert!(query.evaluate(&person_bob));
}

// ==================== Corner Cases ====================

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct NestedOptional {
    id: u64,
    #[dnf(nested)]
    details: OptionalDetails,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct OptionalDetails {
    name: Option<String>,
    count: Option<u32>,
}

#[test]
fn test_nested_with_none_values() {
    let item = NestedOptional {
        id: 1,
        details: OptionalDetails {
            name: None,
            count: None,
        },
    };

    let item_with_value = NestedOptional {
        id: 2,
        details: OptionalDetails {
            name: Some("Test".to_string()),
            count: Some(42),
        },
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (
            &item,
            "details.name",
            Op::EQ,
            Value::None,
            true,
            "nested None equals Value::None",
        ),
        (
            &item_with_value,
            "details.name",
            Op::NE,
            Value::None,
            true,
            "nested Some is not equal to Value::None",
        ),
    ];
    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct DeepNested {
    #[dnf(nested)]
    level1: Level1,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Level1 {
    #[dnf(nested)]
    level2: Level2,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Level2 {
    #[dnf(nested)]
    level3: Level3,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Level3 {
    value: String,
}

#[test]
fn test_deeply_nested_fields() {
    let item = DeepNested {
        level1: Level1 {
            level2: Level2 {
                level3: Level3 {
                    value: "deep".to_string(),
                },
            },
        },
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "level1.level2.level3.value",
            Op::EQ,
            Value::from("deep"),
            true,
            "deeply nested equality",
        ),
        (
            "level1.level2.level3.value",
            Op::STARTS_WITH,
            Value::from("dee"),
            true,
            "deeply nested starts-with",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&item, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct EmptyStringFields {
    name: String,
    description: String,
}

#[test]
fn test_empty_string_fields() {
    let item = EmptyStringFields {
        name: "".to_string(),
        description: "has content".to_string(),
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "name",
            Op::EQ,
            Value::from(""),
            true,
            "empty string equals empty",
        ),
        (
            "name",
            Op::NE,
            Value::from("something"),
            true,
            "empty string not equal to non-empty",
        ),
        (
            "description",
            Op::CONTAINS,
            Value::from(""),
            true,
            "contains empty string matches anything",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&item, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct ZeroValues {
    int_val: i64,
    uint_val: u64,
    float_val: f64,
}

#[test]
fn test_zero_value_fields() {
    let item = ZeroValues {
        int_val: 0,
        uint_val: 0,
        float_val: 0.0,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        ("int_val", Op::EQ, Value::Int(0), true, "zero i64 equality"),
        (
            "uint_val",
            Op::GTE,
            Value::Uint(0),
            true,
            "zero u64 greater-or-equal",
        ),
        (
            "float_val",
            Op::EQ,
            Value::Float(0.0),
            true,
            "zero f64 equality",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&item, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_unknown_nested_field() {
    let person = Person {
        id: 1,
        name: PersonName {
            first: "John".to_string(),
            last: "Doe".to_string(),
        },
        contact: ContactInfo {
            email: "john@example.com".to_string(),
            phone: None,
        },
        age: 30,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "name.middle",
            Op::EQ,
            Value::from("X"),
            false,
            "unknown nested field returns false",
        ),
        (
            "unknown.field",
            Op::EQ,
            Value::from("value"),
            false,
            "unknown top-level prefix returns false",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&person, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct SpecialCharFields {
    unicode_name: String,
    with_newlines: String,
}

#[test]
fn test_unicode_and_special_chars() {
    let item = SpecialCharFields {
        unicode_name: "日本語 émoji 🎉".to_string(),
        with_newlines: "line1\nline2\ttab".to_string(),
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "unicode_name",
            Op::CONTAINS,
            Value::from("日本語"),
            true,
            "contains unicode text",
        ),
        (
            "unicode_name",
            Op::CONTAINS,
            Value::from("🎉"),
            true,
            "contains emoji",
        ),
        (
            "with_newlines",
            Op::CONTAINS,
            Value::from("\n"),
            true,
            "contains newline",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&item, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== Vec Fields ====================

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct UserWithTags {
    id: u64,
    name: String,
    tags: Vec<String>,
    scores: Vec<i32>,
    ratings: Vec<f64>,
    flags: Vec<bool>,
}

#[test]
fn test_vec_field_operations() {
    let user = UserWithTags {
        id: 1,
        name: "Alice".to_string(),
        tags: vec![
            "rust".to_string(),
            "programming".to_string(),
            "web".to_string(),
        ],
        scores: vec![85, 90, 95, 100],
        ratings: vec![4.5, 4.8, 5.0],
        flags: vec![true, false, true],
    };

    // Data-driven test cases
    let test_cases: Vec<(&str, Op, Value, bool, &str)> = vec![
        // Vec<String> CONTAINS
        (
            "tags",
            Op::CONTAINS,
            Value::from("rust"),
            true,
            "tags contains 'rust'",
        ),
        (
            "tags",
            Op::CONTAINS,
            Value::from("programming"),
            true,
            "tags contains 'programming'",
        ),
        (
            "tags",
            Op::CONTAINS,
            Value::from("python"),
            false,
            "tags does not contain 'python'",
        ),
        (
            "tags",
            Op::NOT_CONTAINS,
            Value::from("java"),
            true,
            "tags not contains 'java'",
        ),
        // Vec<i32> CONTAINS
        (
            "scores",
            Op::CONTAINS,
            Value::Int(90),
            true,
            "scores contains 90",
        ),
        (
            "scores",
            Op::CONTAINS,
            Value::Int(100),
            true,
            "scores contains 100",
        ),
        (
            "scores",
            Op::CONTAINS,
            Value::Int(50),
            false,
            "scores does not contain 50",
        ),
        // Vec<f64> CONTAINS
        (
            "ratings",
            Op::CONTAINS,
            Value::Float(4.8),
            true,
            "ratings contains 4.8",
        ),
        (
            "ratings",
            Op::CONTAINS,
            Value::Float(3.0),
            false,
            "ratings does not contain 3.0",
        ),
        // Vec<bool> CONTAINS
        (
            "flags",
            Op::CONTAINS,
            Value::Bool(true),
            true,
            "flags contains true",
        ),
        (
            "flags",
            Op::CONTAINS,
            Value::Bool(false),
            true,
            "flags contains false",
        ),
    ];

    for (field, op, value, expected, desc) in test_cases {
        assert_eq!(
            test_field_condition(&user, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_vec_all_of_operator() {
    let user = UserWithTags {
        id: 1,
        name: "Eve".to_string(),
        tags: vec![
            "rust".to_string(),
            "web".to_string(),
            "backend".to_string(),
            "api".to_string(),
        ],
        scores: vec![],
        ratings: vec![],
        flags: vec![],
    };

    let cases = vec![
        // (op, value, expected, description)
        (
            Op::ALL_OF,
            Value::from(vec!["rust", "web"]),
            true,
            "all specified tags present",
        ),
        (
            Op::ALL_OF,
            Value::from(vec!["backend", "api"]),
            true,
            "second pair of tags present",
        ),
        (
            Op::ALL_OF,
            Value::from(vec!["rust", "python"]),
            false,
            "missing one tag fails",
        ),
    ];
    for (op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "tags", op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_vec_any_of_operator() {
    let user = UserWithTags {
        id: 1,
        name: "Frank".to_string(),
        tags: vec!["rust".to_string(), "go".to_string()],
        scores: vec![80, 85, 90],
        ratings: vec![],
        flags: vec![],
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "tags",
            Op::ANY_OF,
            Value::from(vec!["rust", "python", "java"]),
            true,
            "at least one tag matches",
        ),
        (
            "tags",
            Op::ANY_OF,
            Value::from(vec!["go", "c++"]),
            true,
            "another tag matches",
        ),
        (
            "tags",
            Op::ANY_OF,
            Value::from(vec!["python", "java", "c++"]),
            false,
            "no tag matches",
        ),
        (
            "scores",
            Op::ANY_OF,
            Value::from(vec![70, 80, 100]),
            true,
            "numeric membership",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_vec_empty() {
    let user = UserWithTags {
        id: 1,
        name: "Grace".to_string(),
        tags: vec![],
        scores: vec![],
        ratings: vec![],
        flags: vec![],
    };

    let cases = vec![
        // (op, value, expected, description)
        (
            Op::CONTAINS,
            Value::from("rust"),
            false,
            "empty vec does not contain anything",
        ),
        (
            Op::ALL_OF,
            Value::from(vec![""; 0]),
            true,
            "ALL_OF empty is true",
        ),
        (
            Op::ANY_OF,
            Value::from(vec!["rust"]),
            false,
            "ANY_OF anything on empty is false",
        ),
    ];
    for (op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "tags", op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_vec_zero_copy_evaluation() {
    let tags = vec!["a".to_string(), "b".to_string(), "c".to_string()];

    // The fixture is moved in untransformed; evaluation must not require a clone.
    let user = UserWithTags {
        id: 1,
        name: "Test".to_string(),
        tags,
        scores: vec![],
        ratings: vec![],
        flags: vec![],
    };

    let cases = vec![
        // (value, expected, description)
        (Value::from("a"), true, "contains 'a'"),
        (Value::from("b"), true, "contains 'b'"),
    ];
    for (value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "tags", Op::CONTAINS, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // The evaluated fixture is unchanged.
    assert_eq!(user.tags.len(), 3);
    assert_eq!(
        user.tags,
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct DataWithOptionalVec {
    id: u64,
    tags: Option<Vec<String>>,
    scores: Option<Vec<i32>>,
}

#[test]
fn test_optional_vec_field() {
    // Test with Some(vec)
    let data = DataWithOptionalVec {
        id: 1,
        tags: Some(vec!["rust".to_string(), "web".to_string()]),
        scores: Some(vec![90, 95, 100]),
    };

    let data_none = DataWithOptionalVec {
        id: 2,
        tags: None,
        scores: None,
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (
            &data,
            "tags",
            Op::CONTAINS,
            Value::from("rust"),
            true,
            "Some vec contains",
        ),
        (
            &data,
            "scores",
            Op::CONTAINS,
            Value::Int(95),
            true,
            "Some numeric vec contains",
        ),
        (
            &data_none,
            "tags",
            Op::EQ,
            Value::None,
            true,
            "None tags equals Value::None",
        ),
        (
            &data_none,
            "scores",
            Op::EQ,
            Value::None,
            true,
            "None scores equals Value::None",
        ),
    ];
    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== HashSet Fields ====================

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct UserWithHashSets {
    id: u64,
    name: String,
    tags: HashSet<String>,
    user_ids: HashSet<i32>,
    flags: HashSet<bool>,
}

#[test]
fn test_hashset_field_operations() {
    let mut tags = HashSet::new();
    tags.insert("rust".to_string());
    tags.insert("programming".to_string());
    tags.insert("web".to_string());

    let mut user_ids = HashSet::new();
    user_ids.insert(10);
    user_ids.insert(20);
    user_ids.insert(30);

    let mut flags = HashSet::new();
    flags.insert(true);
    flags.insert(false);

    let user = UserWithHashSets {
        id: 1,
        name: "Alice".to_string(),
        tags,
        user_ids,
        flags,
    };

    // Data-driven test cases
    let test_cases: Vec<(&str, Op, Value, bool, &str)> = vec![
        // HashSet<String> CONTAINS
        (
            "tags",
            Op::CONTAINS,
            Value::from("rust"),
            true,
            "tags contains 'rust'",
        ),
        (
            "tags",
            Op::CONTAINS,
            Value::from("programming"),
            true,
            "tags contains 'programming'",
        ),
        (
            "tags",
            Op::CONTAINS,
            Value::from("python"),
            false,
            "tags does not contain 'python'",
        ),
        // HashSet<i32> CONTAINS
        (
            "user_ids",
            Op::CONTAINS,
            Value::Int(20),
            true,
            "user_ids contains 20",
        ),
        (
            "user_ids",
            Op::CONTAINS,
            Value::Int(99),
            false,
            "user_ids does not contain 99",
        ),
        // HashSet<bool> CONTAINS
        (
            "flags",
            Op::CONTAINS,
            Value::Bool(true),
            true,
            "flags contains true",
        ),
        (
            "flags",
            Op::CONTAINS,
            Value::Bool(false),
            true,
            "flags contains false",
        ),
    ];

    for (field, op, value, expected, desc) in test_cases {
        assert_eq!(
            test_field_condition(&user, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_hashset_all_of_operator() {
    let mut tags = HashSet::new();
    tags.insert("rust".to_string());
    tags.insert("web".to_string());
    tags.insert("backend".to_string());

    let user = UserWithHashSets {
        id: 1,
        name: "Diana".to_string(),
        tags,
        user_ids: HashSet::new(),
        flags: HashSet::new(),
    };

    let cases = vec![
        // (value, expected, description)
        (
            Value::from(vec!["rust", "web"]),
            true,
            "all specified tags present",
        ),
        (
            Value::from(vec!["rust", "python"]),
            false,
            "missing one tag fails",
        ),
    ];
    for (value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "tags", Op::ALL_OF, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_hashset_any_of_operator() {
    let mut tags = HashSet::new();
    tags.insert("rust".to_string());
    tags.insert("go".to_string());

    let user = UserWithHashSets {
        id: 1,
        name: "Eve".to_string(),
        tags,
        user_ids: HashSet::new(),
        flags: HashSet::new(),
    };

    let cases = vec![
        // (value, expected, description)
        (
            Value::from(vec!["rust", "python", "java"]),
            true,
            "at least one tag matches",
        ),
        (
            Value::from(vec!["python", "java", "c++"]),
            false,
            "no tag matches",
        ),
    ];
    for (value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "tags", Op::ANY_OF, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_hashset_empty() {
    let user = UserWithHashSets {
        id: 1,
        name: "Frank".to_string(),
        tags: HashSet::new(),
        user_ids: HashSet::new(),
        flags: HashSet::new(),
    };

    // Empty hashset does not contain anything
    assert!(!test_field_condition(
        &user,
        "tags",
        Op::CONTAINS,
        Value::from("rust")
    ));
}

#[test]
fn test_hashset_membership_operators() {
    let user = UserWithHashSets {
        id: 1,
        name: "Grace".to_string(),
        tags: HashSet::new(),
        user_ids: HashSet::from([1, 2, 3]),
        flags: HashSet::new(),
    };

    let cases = vec![
        // (op, value, expected, description)
        (
            Op::CONTAINS,
            Value::Int(2),
            true,
            "contains a present member",
        ),
        (
            Op::ALL_OF,
            Value::from(vec![1, 2]),
            true,
            "all requested members present",
        ),
        (
            Op::ANY_OF,
            Value::from(vec![3, 99]),
            true,
            "at least one requested member present",
        ),
    ];
    for (op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&user, "user_ids", op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct DataWithOptionalHashSet {
    id: u64,
    tags: Option<HashSet<String>>,
}

#[test]
fn test_optional_hashset_field() {
    // Test with Some(hashset)
    let mut tags = HashSet::new();
    tags.insert("rust".to_string());

    let data = DataWithOptionalHashSet {
        id: 1,
        tags: Some(tags),
    };

    let data_none = DataWithOptionalHashSet { id: 2, tags: None };

    let cases = vec![
        // (data, op, value, expected, description)
        (
            &data,
            Op::CONTAINS,
            Value::from("rust"),
            true,
            "Some hashset contains",
        ),
        (
            &data_none,
            Op::EQ,
            Value::None,
            true,
            "None hashset equals Value::None",
        ),
    ];
    for (data, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, "tags", op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== Deep Nested Fields (3 levels) ====================

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Address {
    street: String,
    city: String,
    zip: String,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Location {
    #[dnf(nested)]
    address: Address,
    building: String,
    floor: u32,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct Organization {
    id: u64,
    name: String,
    #[dnf(nested)]
    location: Location,
    employees: u32,
}

#[test]
fn test_deep_nested_fields_3_levels() {
    let org = Organization {
        id: 42,
        name: "Acme Corp".to_string(),
        location: Location {
            address: Address {
                street: "123 Main St".to_string(),
                city: "Boston".to_string(),
                zip: "02101".to_string(),
            },
            building: "Tower A".to_string(),
            floor: 5,
        },
        employees: 150,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        ("id", Op::EQ, Value::from(42_u64), true, "1 level: id"),
        (
            "name",
            Op::EQ,
            Value::from("Acme Corp"),
            true,
            "1 level: name",
        ),
        (
            "location.building",
            Op::EQ,
            Value::from("Tower A"),
            true,
            "2 levels: building",
        ),
        (
            "location.floor",
            Op::EQ,
            Value::from(5),
            true,
            "2 levels: floor",
        ),
        (
            "location.address.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "3 levels: city",
        ),
        (
            "location.address.street",
            Op::EQ,
            Value::from("123 Main St"),
            true,
            "3 levels: street",
        ),
        (
            "location.address.zip",
            Op::EQ,
            Value::from("02101"),
            true,
            "3 levels: zip",
        ),
        (
            "location.address.city",
            Op::STARTS_WITH,
            Value::from("Bos"),
            true,
            "3 levels: starts-with",
        ),
        (
            "location.address.street",
            Op::CONTAINS,
            Value::from("Main"),
            true,
            "3 levels: contains",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // Complex query with multiple nesting levels
    let query = DnfQuery::builder()
        .or(|c| {
            c.and("employees", Op::GT, 100)
                .and("location.address.city", Op::EQ, "Boston")
                .and("location.floor", Op::GTE, 1)
        })
        .build();
    assert!(query.evaluate(&org));

    // DNF query: (city == "Boston" AND floor > 3) OR (employees > 200)
    let query = DnfQuery::builder()
        .or(|c| {
            c.and("location.address.city", Op::EQ, "Boston")
                .and("location.floor", Op::GT, 3)
        })
        .or(|c| c.and("employees", Op::GT, 200))
        .build();

    assert!(query.evaluate(&org)); // Passes (first conjunction)
}

#[test]
fn test_deep_nested_fields_nonexistent_path() {
    let org = Organization {
        id: 1,
        name: "Test Inc".to_string(),
        location: Location {
            address: Address {
                street: "456 Oak Ave".to_string(),
                city: "Cambridge".to_string(),
                zip: "02138".to_string(),
            },
            building: "Building B".to_string(),
            floor: 2,
        },
        employees: 50,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "location.address.country",
            Op::EQ,
            Value::from("USA"),
            false,
            "incorrect nested field path returns false",
        ),
        (
            "location.address.city.name",
            Op::EQ,
            Value::from("Boston"),
            false,
            "invalid path depth returns false",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== Custom Iterator Attribute ====================

use std::collections::LinkedList;

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct DocumentWithLinkedList {
    id: u64,
    #[dnf(iter)]
    tags: LinkedList<String>,
    #[dnf(iter)]
    scores: LinkedList<i32>,
}

#[test]
fn test_dnf_iter_attribute_with_linked_list() {
    let mut tags = LinkedList::new();
    tags.push_back("rust".to_string());
    tags.push_back("programming".to_string());
    tags.push_back("web".to_string());

    let mut scores = LinkedList::new();
    scores.push_back(85);
    scores.push_back(90);
    scores.push_back(95);

    let doc = DocumentWithLinkedList {
        id: 1,
        tags,
        scores,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "tags",
            Op::CONTAINS,
            Value::from("rust"),
            true,
            "CONTAINS on LinkedList<String>",
        ),
        (
            "tags",
            Op::CONTAINS,
            Value::from("python"),
            false,
            "missing element",
        ),
        (
            "tags",
            Op::ANY_OF,
            Value::from(vec!["rust", "java"]),
            true,
            "ANY_OF on LinkedList<String>",
        ),
        (
            "scores",
            Op::ALL_OF,
            Value::from(vec![85, 90]),
            true,
            "ALL_OF on LinkedList<i32>",
        ),
        (
            "scores",
            Op::CONTAINS,
            Value::from(90),
            true,
            "CONTAINS on LinkedList<i32>",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&doc, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_dnf_iter_field_kind() {
    // Verify #[dnf(iter)] fields are reported as Iter kind
    let fields: Vec<_> = DocumentWithLinkedList::fields().collect();

    let tags_field = fields.iter().find(|f| f.name() == "tags").unwrap();
    assert_eq!(tags_field.kind(), dnf::FieldKind::Iter);

    let scores_field = fields.iter().find(|f| f.name() == "scores").unwrap();
    assert_eq!(scores_field.kind(), dnf::FieldKind::Iter);
}

// ==================== Nested Collections ====================

#[derive(dnf_derive::DnfEvaluable, Debug, Clone)]
struct OfficeLocation {
    city: String,
    zip: String,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct CompanyWithOffices {
    name: String,
    offices: Vec<OfficeLocation>, // Auto-detected as nested
}

#[test]
fn test_nested_vec_any_semantics() {
    let company = CompanyWithOffices {
        name: "Acme Corp".to_string(),
        offices: vec![
            OfficeLocation {
                city: "Boston".to_string(),
                zip: "02101".to_string(),
            },
            OfficeLocation {
                city: "New York".to_string(),
                zip: "10001".to_string(),
            },
            OfficeLocation {
                city: "Chicago".to_string(),
                zip: "60601".to_string(),
            },
        ],
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "offices.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "any office has city Boston",
        ),
        (
            "offices.city",
            Op::EQ,
            Value::from("LA"),
            false,
            "no office has city LA",
        ),
        (
            "offices.city",
            Op::CONTAINS,
            Value::from("New"),
            true,
            "any office city contains New",
        ),
        (
            "offices.zip",
            Op::STARTS_WITH,
            Value::from("100"),
            true,
            "any office zip starts with 100",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&company, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_nested_vec_empty() {
    let company = CompanyWithOffices {
        name: "Empty Corp".to_string(),
        offices: vec![],
    };

    // Empty collection returns false
    assert!(!test_field_condition(
        &company,
        "offices.city",
        Op::EQ,
        Value::from("Boston")
    ));
}

// Regression: an operator that does not apply to the leaf field must stay false
// when negated, on every nested/collection dispatch path.
#[derive(dnf_derive::DnfEvaluable, Debug, Clone)]
struct NestedCity {
    city: String,
}

#[derive(dnf_derive::DnfEvaluable, Debug, Clone)]
struct NegationFixture {
    city: String,
    #[dnf(nested)]
    address: NestedCity,
    offices: Vec<NestedCity>,
    optional_offices: Option<Vec<NestedCity>>,
    branches: HashMap<String, NestedCity>,
    optional_branches: Option<HashMap<String, NestedCity>>,
    labels: HashMap<String, String>,
}

fn negation_fixture() -> NegationFixture {
    let branch = NestedCity {
        city: "Paris".to_string(),
    };
    NegationFixture {
        city: "Paris".to_string(),
        address: NestedCity {
            city: "Paris".to_string(),
        },
        offices: vec![branch.clone()],
        optional_offices: Some(vec![branch.clone()]),
        branches: HashMap::from([("hq".to_string(), branch.clone())]),
        optional_branches: Some(HashMap::from([("hq".to_string(), branch)])),
        labels: HashMap::from([("kind".to_string(), "office".to_string())]),
    }
}

#[test]
fn test_inapplicable_negated_operator_stays_false() {
    let fixture = negation_fixture();
    let range = || Value::from(vec![1i64, 2]);

    // (field, operator, value, expected, description)
    let cases = vec![
        // Control: direct and scalar-nested fields are already correct.
        ("city", Op::NOT_BETWEEN, range(), false, "scalar string"),
        (
            "address.city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "scalar nested",
        ),
        // Nested collections and maps used to flip inapplicable `false` to `true`.
        (
            "offices.city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested Vec",
        ),
        (
            "optional_offices.city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested Option<Vec>",
        ),
        (
            "branches.@values.city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested map @values",
        ),
        (
            "optional_branches.@values.city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested Option<map> @values",
        ),
        (
            "branches[\"hq\"].city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested map at key",
        ),
        (
            "optional_branches[\"hq\"].city",
            Op::NOT_BETWEEN,
            range(),
            false,
            "nested Option<map> at key",
        ),
        (
            "labels.[\"kind\"]",
            Op::NOT_BETWEEN,
            range(),
            false,
            "plain map at key",
        ),
        // Applicable operators keep their normal negated semantics.
        (
            "offices.city",
            Op::NE,
            Value::from("Rome"),
            true,
            "nested Vec NE: no city matches Rome",
        ),
        (
            "offices.city",
            Op::NE,
            Value::from("Paris"),
            false,
            "nested Vec NE: a city matches Paris",
        ),
        (
            "labels.[\"missing\"]",
            Op::NE,
            Value::from("x"),
            true,
            "missing key behaves like null for NE",
        ),
    ];

    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&fixture, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_inapplicable_negated_operator_on_absent_optional_fields() {
    let fixture = NegationFixture {
        optional_offices: None,
        optional_branches: None,
        ..negation_fixture()
    };

    let cases = vec![
        (
            "optional_offices.city",
            Op::EQ,
            Value::from("Paris"),
            false,
            "absent Option<Vec> EQ",
        ),
        (
            "optional_offices.city",
            Op::NE,
            Value::from("Paris"),
            true,
            "absent Option<Vec> NE",
        ),
    ];

    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&fixture, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

use std::collections::HashMap;

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct OrgWithBranches {
    name: String,
    branches: HashMap<String, OfficeLocation>, // Auto-detected
}

#[test]
fn test_nested_hashmap_values_any_semantics() {
    let mut branches = HashMap::new();
    branches.insert(
        "hq".to_string(),
        OfficeLocation {
            city: "Boston".to_string(),
            zip: "02101".to_string(),
        },
    );
    branches.insert(
        "west".to_string(),
        OfficeLocation {
            city: "Seattle".to_string(),
            zip: "98101".to_string(),
        },
    );

    let org = OrgWithBranches {
        name: "Tech Inc".to_string(),
        branches,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "branches.@values.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "@values: any branch has city Boston",
        ),
        (
            "branches.@values.city",
            Op::EQ,
            Value::from("Chicago"),
            false,
            "@values: no branch has city Chicago",
        ),
        (
            "branches.@values.zip",
            Op::STARTS_WITH,
            Value::from("98"),
            true,
            "@values: Seattle zip starts with 98",
        ),
        (
            "branches.@values.zip",
            Op::CONTAINS,
            Value::from("021"),
            true,
            "@values: Boston zip contains 021",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_nested_hashmap_keys_access() {
    let mut branches = HashMap::new();
    branches.insert(
        "headquarters".to_string(),
        OfficeLocation {
            city: "Boston".to_string(),
            zip: "02101".to_string(),
        },
    );
    branches.insert(
        "west_coast".to_string(),
        OfficeLocation {
            city: "Seattle".to_string(),
            zip: "98101".to_string(),
        },
    );

    let org = OrgWithBranches {
        name: "Tech Inc".to_string(),
        branches,
    };

    let cases = vec![
        // (value, expected, description)
        (
            Value::from("headquarters"),
            true,
            "existing key is contained",
        ),
        (Value::from("europe"), false, "missing key is not contained"),
    ];
    for (value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, "branches.@keys", Op::CONTAINS, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_nested_hashmap_specific_key_access() {
    let mut branches = HashMap::new();
    branches.insert(
        "hq".to_string(),
        OfficeLocation {
            city: "Boston".to_string(),
            zip: "02101".to_string(),
        },
    );
    branches.insert(
        "west".to_string(),
        OfficeLocation {
            city: "Seattle".to_string(),
            zip: "98101".to_string(),
        },
    );

    let org = OrgWithBranches {
        name: "Tech Inc".to_string(),
        branches,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "branches.[\"hq\"].city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "specific key access matches",
        ),
        (
            "branches.[\"hq\"].city",
            Op::EQ,
            Value::from("Seattle"),
            false,
            "specific key access with wrong value",
        ),
        (
            "branches.[\"west\"].zip",
            Op::STARTS_WITH,
            Value::from("98"),
            true,
            "specific key starts-with",
        ),
        (
            "branches.[\"nonexistent\"].city",
            Op::EQ,
            Value::from("Boston"),
            false,
            "missing key returns false",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_nested_hashmap_malformed_key_does_not_panic() {
    let mut branches = HashMap::new();
    branches.insert(
        "hq".to_string(),
        OfficeLocation {
            city: "Boston".to_string(),
            zip: "02101".to_string(),
        },
    );
    let org = OrgWithBranches {
        name: "Tech Inc".to_string(),
        branches,
    };

    let cases = vec![
        // (field path, description)
        ("branches.[\"]", "lone quote-bracket (end_bracket == 1)"),
        ("branches.[\"\"]", "empty key"),
        ("branches.[\"\"].city", "empty key with tail"),
        ("branches.[\"hq\"]", "key without tail"),
        ("branches.[\"hq", "unterminated key"),
    ];
    for (field, desc) in cases {
        assert!(
            !test_field_condition(&org, field, Op::EQ, Value::from("Boston")),
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_nested_vec_with_query_builder() {
    let company = CompanyWithOffices {
        name: "Acme Corp".to_string(),
        offices: vec![
            OfficeLocation {
                city: "Boston".to_string(),
                zip: "02101".to_string(),
            },
            OfficeLocation {
                city: "New York".to_string(),
                zip: "10001".to_string(),
            },
        ],
    };

    // Build query: name == "Acme Corp" AND offices.city == "Boston"
    let query = DnfQuery::builder()
        .or(|c| {
            c.and("name", Op::EQ, "Acme Corp")
                .and("offices.city", Op::EQ, "Boston")
        })
        .build();

    assert!(query.evaluate(&company));

    // Build query: offices.city == "LA" (should fail)
    let query = DnfQuery::builder()
        .or(|c| c.and("offices.city", Op::EQ, "LA"))
        .build();

    assert!(!query.evaluate(&company));
}

// ==================== Cow<str> Tests ====================

use std::borrow::Cow;

#[derive(dnf_derive::DnfEvaluable)]
struct DocWithCow {
    title: Cow<'static, str>,
    content: String,
    status: Cow<'static, str>,
}

#[test]
fn test_cow_str_field() {
    let test_cases = vec![
        // (field, op, value, expected, description)
        (
            "title",
            Op::EQ,
            Value::from("Hello"),
            true,
            "borrowed cow equals",
        ),
        (
            "title",
            Op::NE,
            Value::from("World"),
            true,
            "borrowed cow not equals",
        ),
        (
            "title",
            Op::CONTAINS,
            Value::from("ell"),
            true,
            "borrowed cow contains",
        ),
        (
            "title",
            Op::STARTS_WITH,
            Value::from("Hel"),
            true,
            "borrowed cow starts with",
        ),
        (
            "title",
            Op::ENDS_WITH,
            Value::from("lo"),
            true,
            "borrowed cow ends with",
        ),
        (
            "status",
            Op::EQ,
            Value::from("active"),
            true,
            "owned cow equals",
        ),
    ];

    let doc = DocWithCow {
        title: Cow::Borrowed("Hello"),
        content: "Some content".to_string(),
        status: Cow::Owned("active".to_string()),
    };

    for (field, op, value, expected, desc) in test_cases {
        assert_eq!(
            test_field_condition(&doc, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_cow_str_with_complex_query() {
    let doc = DocWithCow {
        title: Cow::Borrowed("Rust Guide"),
        content: "Learn Rust programming".to_string(),
        status: Cow::Owned("published".to_string()),
    };

    // Query: title CONTAINS "Rust" AND status == "published"
    let query = DnfQuery::builder()
        .or(|c| {
            c.and("title", Op::CONTAINS, "Rust")
                .and("status", Op::EQ, "published")
        })
        .build();

    assert!(query.evaluate(&doc));

    // Query: title == "Rust Guide" OR status == "draft"
    let query2 = DnfQuery::builder()
        .or(|c| c.and("title", Op::EQ, "Rust Guide"))
        .or(|c| c.and("status", Op::EQ, "draft"))
        .build();

    assert!(query2.evaluate(&doc)); // Should pass because first conjunction matches
}

#[derive(dnf_derive::DnfEvaluable)]
struct DocWithOptionalCow {
    title: Option<Cow<'static, str>>,
    tags: Option<Vec<Cow<'static, str>>>,
}

#[test]
fn test_optional_cow_str_field() {
    let doc = DocWithOptionalCow {
        title: Some(Cow::Borrowed("Test")),
        tags: None,
    };

    let doc_none = DocWithOptionalCow {
        title: None,
        tags: None,
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (
            &doc,
            "title",
            Op::EQ,
            Value::from("Test"),
            true,
            "Some cow equals",
        ),
        (
            &doc,
            "title",
            Op::CONTAINS,
            Value::from("es"),
            true,
            "Some cow contains",
        ),
        (
            &doc_none,
            "title",
            Op::EQ,
            Value::None,
            true,
            "None cow equals Value::None",
        ),
    ];
    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== Box<str> Tests ====================

#[derive(dnf_derive::DnfEvaluable)]
struct DocWithBoxStr {
    title: Box<str>,
    tag: Box<str>,
    nickname: Option<Box<str>>,
}

#[test]
fn test_box_str_field() {
    let doc = DocWithBoxStr {
        title: "Hello".into(),
        tag: "rust".into(),
        nickname: Some("rusty".into()),
    };

    let doc_none = DocWithBoxStr {
        title: "x".into(),
        tag: "y".into(),
        nickname: None,
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (&doc, "title", Op::EQ, Value::from("Hello"), true, "equals"),
        (
            &doc,
            "title",
            Op::NE,
            Value::from("World"),
            true,
            "not equals",
        ),
        (
            &doc,
            "title",
            Op::CONTAINS,
            Value::from("ell"),
            true,
            "contains",
        ),
        (
            &doc,
            "title",
            Op::STARTS_WITH,
            Value::from("Hel"),
            true,
            "starts with",
        ),
        (
            &doc,
            "title",
            Op::ENDS_WITH,
            Value::from("lo"),
            true,
            "ends with",
        ),
        (
            &doc,
            "tag",
            Op::EQ,
            Value::from("rust"),
            true,
            "second field equals",
        ),
        (
            &doc,
            "nickname",
            Op::EQ,
            Value::from("rusty"),
            true,
            "Some<Box<str>> equals",
        ),
        (
            &doc,
            "nickname",
            Op::CONTAINS,
            Value::from("ust"),
            true,
            "Some<Box<str>> contains",
        ),
        (
            &doc_none,
            "nickname",
            Op::EQ,
            Value::None,
            true,
            "None<Box<str>> equals Value::None",
        ),
    ];

    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

// ==================== D2 + D3 review regression ====================
//
// One consolidated regression test for the `doc/REVIEW.md` derive issues:
// - D2: nested collection negations must apply `inverse` outside the iteration
//   (empty/`None` collections included).
// - D3: `Option<Nested>` presence (`== null` / `!= null`), dotted syntax for
//   plain maps (`@keys` / `@values` / `["key"]`), and full-path validation
//   (reject `scalar.tail`, `collection.unknown`, targetless maps).

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct DocWithMetadata {
    title: String,
    metadata: HashMap<String, String>,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct CompanyWithOptionalOffices {
    name: String,
    offices: Option<Vec<OfficeLocation>>,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct OrgWithOptionalBranches {
    name: String,
    branches: Option<HashMap<String, OfficeLocation>>,
}

#[derive(dnf_derive::DnfEvaluable, Debug)]
struct PersonWithOptionalAddress {
    name: String,
    #[dnf(nested)]
    address: Option<Address>,
}

/// Returns whether `field op value` passes validation for `T`.
fn validates<T: DnfEvaluable>(field: &str, op: Op, value: Value) -> bool {
    DnfQuery::builder()
        .or(|c| c.and(field.to_string(), op, value))
        .build()
        .validate::<T>()
        .is_ok()
}

#[test]
fn test_nested_collection_negation_applies_outside_iteration() {
    // Negated forms on a populated collection mean "no element matches".
    let company = CompanyWithOffices {
        name: "Acme".into(),
        offices: vec![
            OfficeLocation {
                city: "Boston".into(),
                zip: "02101".into(),
            },
            OfficeLocation {
                city: "New York".into(),
                zip: "10001".into(),
            },
        ],
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "offices.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "positive form matches an element",
        ),
        (
            "offices.city",
            Op::NE,
            Value::from("Boston"),
            false,
            "negated equality is false when an element matches",
        ),
        (
            "offices.city",
            Op::NOT_CONTAINS,
            Value::from("Bos"),
            false,
            "negated contains is false when an element matches",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&company, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // An empty collection: `==` is false and `!=` flips it to true.
    let empty = CompanyWithOffices {
        name: "Empty".into(),
        offices: vec![],
    };

    let cases = vec![
        (
            "offices.city",
            Op::EQ,
            Value::from("Boston"),
            false,
            "empty collection equality is false",
        ),
        (
            "offices.city",
            Op::NE,
            Value::from("Boston"),
            true,
            "inverse flips the empty result",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&empty, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // A `None` collection behaves like an empty one.
    let none_offices = CompanyWithOptionalOffices {
        name: "None".into(),
        offices: None,
    };

    let cases = vec![
        (
            "offices.city",
            Op::EQ,
            Value::from("Boston"),
            false,
            "None collection equality is false",
        ),
        (
            "offices.city",
            Op::NE,
            Value::from("Boston"),
            true,
            "None collection inverse is true",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&none_offices, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // Map `@values` negation on a populated map.
    let mut branches = HashMap::new();
    branches.insert(
        "hq".into(),
        OfficeLocation {
            city: "Boston".into(),
            zip: "02101".into(),
        },
    );
    let org = OrgWithBranches {
        name: "Tech".into(),
        branches,
    };

    let cases = vec![(
        "branches.@values.city",
        Op::NE,
        Value::from("Boston"),
        false,
        "@values negation is false when a value matches",
    )];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&org, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    // Map `@values` / `@keys` on a `None` map.
    let none_branches = OrgWithOptionalBranches {
        name: "None".into(),
        branches: None,
    };

    let cases = vec![
        (
            "branches.@values.city",
            Op::EQ,
            Value::from("Boston"),
            false,
            "None map @values equality is false",
        ),
        (
            "branches.@values.city",
            Op::NE,
            Value::from("Boston"),
            true,
            "None map @values inverse is true",
        ),
        (
            "branches.@keys",
            Op::CONTAINS,
            Value::from("hq"),
            false,
            "None map @keys contains is false",
        ),
        (
            "branches.@keys",
            Op::NOT_CONTAINS,
            Value::from("hq"),
            true,
            "None map @keys negated contains is true",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&none_branches, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_option_nested_presence() {
    let no_addr = PersonWithOptionalAddress {
        name: "A".into(),
        address: None,
    };
    let with_addr = PersonWithOptionalAddress {
        name: "B".into(),
        address: Some(Address {
            street: "1 Main".into(),
            city: "Boston".into(),
            zip: "02101".into(),
        }),
    };

    let cases = vec![
        // (data, field, op, value, expected, description)
        (
            &no_addr,
            "address",
            Op::EQ,
            Value::None,
            true,
            "absent Option<Nested> equals Value::None",
        ),
        (
            &no_addr,
            "address",
            Op::NE,
            Value::None,
            false,
            "absent Option<Nested> is not unequal to Value::None",
        ),
        (
            &with_addr,
            "address",
            Op::EQ,
            Value::None,
            false,
            "present Option<Nested> is not equal to Value::None",
        ),
        (
            &with_addr,
            "address",
            Op::NE,
            Value::None,
            true,
            "present Option<Nested> is unequal to Value::None",
        ),
        (
            &with_addr,
            "address.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "nested access works through the Option",
        ),
    ];
    for (data, field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(data, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_plain_map_dotted_syntax() {
    let mut metadata = HashMap::new();
    metadata.insert("author".into(), "Alice".into());
    metadata.insert("version".into(), "1.0".into());
    let doc = DocWithMetadata {
        title: "README".into(),
        metadata,
    };

    let cases = vec![
        // (field, op, value, expected, description)
        (
            "metadata.@keys",
            Op::CONTAINS,
            Value::from("author"),
            true,
            "@keys contains an existing key",
        ),
        (
            "metadata.@keys",
            Op::CONTAINS,
            Value::from("nope"),
            false,
            "@keys does not contain a missing key",
        ),
        (
            "metadata.@values",
            Op::CONTAINS,
            Value::from("Alice"),
            true,
            "@values contains an existing value",
        ),
        (
            "metadata.[\"author\"]",
            Op::EQ,
            Value::from("Alice"),
            true,
            "bracket key access matches",
        ),
        (
            "metadata.[\"nope\"]",
            Op::EQ,
            Value::from("Alice"),
            false,
            "missing bracket key equality is false",
        ),
        (
            "metadata.[\"nope\"]",
            Op::NE,
            Value::from("Alice"),
            true,
            "missing bracket key negation is true",
        ),
    ];
    for (field, op, value, expected, desc) in cases {
        assert_eq!(
            test_field_condition(&doc, field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}

#[test]
fn test_full_path_validation() {
    // Valid nested paths are accepted; invalid tails are rejected.
    let company_cases = vec![
        (
            "offices.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "valid collection field path",
        ),
        (
            "offices.nope",
            Op::EQ,
            Value::from("x"),
            false,
            "unknown collection tail is rejected",
        ),
        (
            "name.foo",
            Op::EQ,
            Value::from("x"),
            false,
            "tail on a scalar is rejected",
        ),
    ];
    for (field, op, value, expected, desc) in company_cases {
        assert_eq!(
            validates::<CompanyWithOffices>(field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    let org_cases = vec![
        (
            "branches.@keys",
            Op::CONTAINS,
            Value::from("hq"),
            true,
            "valid @keys path",
        ),
        (
            "branches.@values.city",
            Op::EQ,
            Value::from("Boston"),
            true,
            "valid @values nested path",
        ),
        (
            "branches.@values.nope",
            Op::EQ,
            Value::from("x"),
            false,
            "unknown @values tail is rejected",
        ),
    ];
    for (field, op, value, expected, desc) in org_cases {
        assert_eq!(
            validates::<OrgWithBranches>(field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }

    let doc_cases = vec![
        (
            "metadata.@keys",
            Op::CONTAINS,
            Value::from("author"),
            true,
            "valid @keys path",
        ),
        (
            "metadata.[\"author\"]",
            Op::EQ,
            Value::from("Alice"),
            true,
            "valid bracket key path",
        ),
        (
            "metadata",
            Op::EQ,
            Value::from("x"),
            false,
            "a map needs a target, scalar comparison is rejected",
        ),
        (
            "metadata",
            Op::EQ,
            Value::keys("author"),
            true,
            "a map-targeted value is accepted",
        ),
    ];
    for (field, op, value, expected, desc) in doc_cases {
        assert_eq!(
            validates::<DocWithMetadata>(field, op, value),
            expected,
            "Failed: {}",
            desc
        );
    }
}
