use crate::{Condition, Conjunction, DnfQuery, Op, OpRegistry, Value};

/// Constructs a [`DnfQuery`] with a fluent API.
///
/// Each [`or`](Self::or) adds a conjunction (*OR* clause); inside the closure, `and` adds a
/// condition (*AND* clause). [`build`](Self::build) produces the query.
///
/// # Examples
///
/// ```
/// use dnf::{DnfQuery, Op};
///
/// let query = DnfQuery::builder()
///     .or(|c| c.and("age", Op::GT, 18)
///              .and("country", Op::EQ, "US"))
///     .or(|c| c.and("premium", Op::EQ, true))
///     .build();
///
/// assert_eq!(query.len(), 2);
/// ```
#[derive(Default, Debug)]
pub struct QueryBuilder {
    conjunctions: Vec<Conjunction>,
    custom_ops: Option<OpRegistry>,
}

impl QueryBuilder {
    pub(crate) fn new() -> Self {
        Self {
            conjunctions: Vec::new(),
            custom_ops: None,
        }
    }

    /// Parses a query string using the field metadata of `T`.
    ///
    /// One-shot constructor: it returns a query, not a builder, so it cannot be chained. See
    /// [`parse`](Self::parse) to merge a parsed query into an existing builder and to supply
    /// custom operators (this entry point does not enable them).
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), dnf::DnfError> {
    /// # #[cfg(feature = "derive")]
    /// # {
    /// use dnf::{DnfEvaluable, QueryBuilder};
    ///
    /// #[derive(DnfEvaluable)]
    /// struct User { age: u32 }
    ///
    /// let query = QueryBuilder::from_query::<User>("age > 18")?;
    /// assert_eq!(query.len(), 1);
    /// # }
    /// # Ok::<(), dnf::DnfError>(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a parser [`DnfError`](crate::DnfError) if `query` is invalid, or
    /// [`DnfError::UnknownField`](crate::DnfError::UnknownField) if it references a field not on `T`.
    #[cfg(feature = "parser")]
    pub fn from_query<T: crate::DnfEvaluable>(query: &str) -> Result<DnfQuery, crate::DnfError> {
        DnfQuery::parse::<T>(query)
    }

    /// Parses a query string and appends its conjunctions to this builder.
    ///
    /// Custom operators registered via [`with_custom_op`](Self::with_custom_op) or
    /// [`with_custom_ops`](Self::with_custom_ops) are recognized by the parser.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), dnf::DnfError> {
    /// # #[cfg(feature = "derive")]
    /// # {
    /// use dnf::{DnfEvaluable, DnfQuery, Op};
    ///
    /// #[derive(DnfEvaluable)]
    /// struct User { age: u32, premium: bool }
    ///
    /// let query = DnfQuery::builder()
    ///     .parse::<User>("age > 18")?
    ///     .or(|c| c.and("premium", Op::EQ, true))
    ///     .build();
    ///
    /// assert_eq!(query.len(), 2);
    /// # }
    /// # Ok::<(), dnf::DnfError>(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns a parser [`DnfError`](crate::DnfError) if `query` is invalid, or
    /// [`DnfError::UnknownField`](crate::DnfError::UnknownField) if it references a field not on `T`.
    #[cfg(feature = "parser")]
    pub fn parse<T: crate::DnfEvaluable>(mut self, query: &str) -> Result<Self, crate::DnfError> {
        let fields: Vec<_> = T::fields().collect();
        let custom_op_names = self.custom_ops.as_ref().map(|reg| reg.operator_names());
        let novalue_ops = self.custom_ops.as_ref().map(|reg| reg.novalue_ops());
        let parsed_query =
            crate::parser::parse_with_fields(query, &fields, custom_op_names, novalue_ops)?;

        self.conjunctions.extend(parsed_query.into_conjunctions());

        Ok(self)
    }

    /// Appends a conjunction (an *OR* clause) to the query.
    ///
    /// The closure receives a builder on which `and` chains conditions. An empty conjunction is kept
    /// and evaluates to `true`, matching [`Conjunction`] semantics.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op};
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18).and("country", Op::EQ, "US"))
    ///     .or(|c| c.and("premium", Op::EQ, true))
    ///     .build();
    ///
    /// assert_eq!(query.len(), 2);
    /// ```
    #[must_use]
    pub fn or<F>(mut self, f: F) -> Self
    where
        F: FnOnce(ConjunctionBuilder) -> ConjunctionBuilder,
    {
        let builder = ConjunctionBuilder::default();
        let builder = f(builder);
        self.conjunctions.push(builder.build());
        self
    }

    /// Merges another query's conjunctions into this builder (OR combination).
    ///
    /// Custom operators on `query` are merged in; on name collision, `query`'s entry wins.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op};
    ///
    /// let premium = DnfQuery::builder()
    ///     .or(|c| c.and("premium", Op::EQ, true))
    ///     .build();
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18))
    ///     .or_query(premium)
    ///     .build();
    ///
    /// assert_eq!(query.len(), 2);
    /// ```
    #[must_use]
    pub fn or_query(mut self, query: DnfQuery) -> Self {
        let (conjunctions, custom_ops) = query.into_parts();
        crate::query::merge_into(
            &mut self.conjunctions,
            &mut self.custom_ops,
            conjunctions,
            custom_ops,
        );
        self
    }

    /// Attaches a custom operator registry to the query being built.
    ///
    /// Replaces any registry already set. To register a single operator without building an
    /// [`OpRegistry`] first, see [`with_custom_op`](Self::with_custom_op).
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op, OpRegistry, Value};
    ///
    /// let mut registry = OpRegistry::new();
    /// registry.register("IS_ADULT", true, |field, _| {
    ///     matches!(field, Value::Int(n) if *n >= 18)
    /// });
    ///
    /// let query = DnfQuery::builder()
    ///     .with_custom_ops(registry)
    ///     .or(|c| c.and("age", Op::custom("IS_ADULT"), Value::None))
    ///     .build();
    ///
    /// assert!(query.has_custom_op("IS_ADULT"));
    /// ```
    #[must_use]
    pub fn with_custom_ops(mut self, registry: OpRegistry) -> Self {
        self.custom_ops = Some(registry);
        self
    }

    /// Registers a custom operator on the builder's registry.
    ///
    /// `name` is the operator's identifier; `novalue` is `true` if it takes no right-hand value in a
    /// parsed query (e.g. `age IS_ADULT`, not `age IS_ADULT 1`); `f` is the evaluator
    /// `(field_value, query_value) -> bool`. An [`OpRegistry`] is created lazily on first call.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op, Value};
    ///
    /// let query = DnfQuery::builder()
    ///     .with_custom_op("IS_ADULT", true, |field, _| {
    ///         matches!(field, Value::Int(n) if *n >= 18)
    ///     })
    ///     .or(|c| c.and("age", Op::custom("IS_ADULT"), Value::None))
    ///     .build();
    ///
    /// assert!(query.has_custom_op("IS_ADULT"));
    /// ```
    #[must_use]
    pub fn with_custom_op<F>(mut self, name: impl Into<Box<str>>, novalue: bool, f: F) -> Self
    where
        F: Fn(&Value, &Value) -> bool + Send + Sync + 'static,
    {
        self.custom_ops
            .get_or_insert_with(OpRegistry::new)
            .register(name, novalue, f);
        self
    }

    /// Validates field names and custom operators against type `T`.
    ///
    /// Validation is terminal: the returned [`Validated`](crate::Validated) builder
    /// only exposes [`build`](crate::Validated::build), so no conditions can be
    /// added after this call.
    ///
    /// # Examples
    ///
    /// ```
    /// # fn main() -> Result<(), dnf::DnfError> {
    /// # #[cfg(feature = "derive")]
    /// # {
    /// use dnf::{DnfEvaluable, DnfQuery, Op};
    ///
    /// #[derive(DnfEvaluable)]
    /// struct User { age: u32, name: String }
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18))
    ///     .validate::<User>()?
    ///     .build();
    ///
    /// assert_eq!(query.len(), 1);
    /// # }
    /// # Ok::<(), dnf::DnfError>(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// - [`DnfError::UnknownField`](crate::DnfError::UnknownField) if a condition references a field
    ///   not declared on `T`.
    /// - [`DnfError::UnregisteredCustomOp`](crate::DnfError::UnregisteredCustomOp) if a condition
    ///   uses a custom operator not registered on this builder.
    /// - [`DnfError::InvalidMapTarget`](crate::DnfError::InvalidMapTarget) if a map-targeted
    ///   [`Value`] (such as [`Value::AtKey`]) is applied to a non-map field.
    pub fn validate<T: crate::DnfEvaluable>(
        self,
    ) -> Result<crate::Validated<Self>, crate::DnfError> {
        for conj in &self.conjunctions {
            conj.validate::<T>(&|name| self.custom_ops.as_ref().is_some_and(|r| r.contains(name)))?;
        }
        Ok(crate::Validated::new(self))
    }

    /// Builds the final [`DnfQuery`].
    ///
    /// Empty conjunctions are kept and evaluate to `true`, matching [`Conjunction`] semantics. A
    /// query with no OR clauses is always-false: it matches nothing and displays as `false`.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op};
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18))
    ///     .build();
    ///
    /// assert_eq!(query.len(), 1);
    /// ```
    #[must_use]
    pub fn build(self) -> DnfQuery {
        let mut query = DnfQuery::from_conjunctions(self.conjunctions);
        if let Some(custom_ops) = self.custom_ops {
            query = query.set_custom_ops(custom_ops);
        }
        query
    }
}

/// Builds a single conjunction (an *AND* clause).
///
/// Obtained via the closure passed to [`QueryBuilder::or`]. Each [`and`](Self::and) appends one
/// [`Condition`].
#[derive(Default)]
pub struct ConjunctionBuilder {
    conditions: Vec<Condition>,
}

impl ConjunctionBuilder {
    /// Appends a `field operator value` condition to this conjunction.
    ///
    /// # Examples
    ///
    /// ```
    /// use dnf::{DnfQuery, Op};
    ///
    /// let query = DnfQuery::builder()
    ///     .or(|c| c.and("age", Op::GT, 18).and("country", Op::EQ, "US"))
    ///     .build();
    ///
    /// assert_eq!(query.condition_count(), 2);
    /// ```
    #[must_use]
    pub fn and(
        mut self,
        field_name: impl Into<Box<str>>,
        operator: Op,
        value: impl Into<Value>,
    ) -> Self {
        self.conditions
            .push(Condition::new(field_name, operator, value));
        self
    }

    pub(crate) fn build(self) -> Conjunction {
        Conjunction::from_conditions(self.conditions)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Op;

    // ==================== Data-Driven Structure Tests ====================

    /// Test case for query builder structure validation
    struct BuilderStructureCase {
        name: &'static str,
        build_fn: fn() -> DnfQuery,
        expected_conjunctions: usize,
        expected_conditions_per_conjunction: Vec<usize>,
    }

    #[test]
    fn test_builder_structure() {
        let cases = vec![
            BuilderStructureCase {
                name: "empty query",
                build_fn: || QueryBuilder::new().build(),
                expected_conjunctions: 0,
                expected_conditions_per_conjunction: vec![],
            },
            BuilderStructureCase {
                name: "single condition",
                build_fn: || QueryBuilder::new().or(|c| c.and("age", Op::GT, 18)).build(),
                expected_conjunctions: 1,
                expected_conditions_per_conjunction: vec![1],
            },
            BuilderStructureCase {
                name: "two conditions in one conjunction (AND)",
                build_fn: || {
                    QueryBuilder::new()
                        .or(|c| c.and("age", Op::GT, 18).and("country", Op::EQ, "US"))
                        .build()
                },
                expected_conjunctions: 1,
                expected_conditions_per_conjunction: vec![2],
            },
            BuilderStructureCase {
                name: "two conjunctions (OR)",
                build_fn: || {
                    QueryBuilder::new()
                        .or(|c| c.and("age", Op::GT, 18))
                        .or(|c| c.and("premium", Op::EQ, true))
                        .build()
                },
                expected_conjunctions: 2,
                expected_conditions_per_conjunction: vec![1, 1],
            },
            BuilderStructureCase {
                name: "complex: (A AND B) OR (C AND D)",
                build_fn: || {
                    QueryBuilder::new()
                        .or(|c| c.and("age", Op::GT, 18).and("country", Op::EQ, "US"))
                        .or(|c| c.and("premium", Op::EQ, true).and("verified", Op::EQ, true))
                        .build()
                },
                expected_conjunctions: 2,
                expected_conditions_per_conjunction: vec![2, 2],
            },
            BuilderStructureCase {
                name: "many conditions in single conjunction",
                build_fn: || {
                    QueryBuilder::new()
                        .or(|c| {
                            c.and("a", Op::EQ, 1)
                                .and("b", Op::EQ, 2)
                                .and("c", Op::EQ, 3)
                                .and("d", Op::EQ, 4)
                                .and("e", Op::EQ, 5)
                        })
                        .build()
                },
                expected_conjunctions: 1,
                expected_conditions_per_conjunction: vec![5],
            },
            BuilderStructureCase {
                name: "many conjunctions with single condition each",
                build_fn: || {
                    QueryBuilder::new()
                        .or(|c| c.and("a", Op::EQ, 1))
                        .or(|c| c.and("b", Op::EQ, 2))
                        .or(|c| c.and("c", Op::EQ, 3))
                        .or(|c| c.and("d", Op::EQ, 4))
                        .or(|c| c.and("e", Op::EQ, 5))
                        .build()
                },
                expected_conjunctions: 5,
                expected_conditions_per_conjunction: vec![1, 1, 1, 1, 1],
            },
            BuilderStructureCase {
                name: "empty conjunction (kept)",
                build_fn: || QueryBuilder::new().or(|c| c).build(),
                expected_conjunctions: 1,
                expected_conditions_per_conjunction: vec![0],
            },
        ];

        for case in cases {
            let query = (case.build_fn)();

            assert_eq!(
                query.conjunctions().len(),
                case.expected_conjunctions,
                "Failed '{}': conjunction count mismatch",
                case.name
            );

            for (i, &expected_count) in case.expected_conditions_per_conjunction.iter().enumerate()
            {
                assert_eq!(
                    query.conjunctions()[i].conditions().len(),
                    expected_count,
                    "Failed '{}': condition count mismatch in conjunction {}",
                    case.name,
                    i
                );
            }
        }
    }

    // ==================== Value Type Tests ====================

    #[test]
    fn test_builder_value_types() {
        type TestCase = (&'static str, fn() -> DnfQuery);

        // Test various value types can be used with the builder
        let test_cases: Vec<TestCase> = vec![
            ("i64", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 42i64))
                    .build()
            }),
            ("i32", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 42i32))
                    .build()
            }),
            ("u64", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 42u64))
                    .build()
            }),
            ("u32", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 42u32))
                    .build()
            }),
            ("f64", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 3.34f64))
                    .build()
            }),
            ("f32", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, 3.34f32))
                    .build()
            }),
            ("bool true", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, true))
                    .build()
            }),
            ("bool false", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, false))
                    .build()
            }),
            ("&str", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, "hello"))
                    .build()
            }),
            ("String", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, String::from("hello")))
                    .build()
            }),
            ("empty string", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::EQ, ""))
                    .build()
            }),
            ("Vec<i64>", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::ANY_OF, vec![1i64, 2, 3]))
                    .build()
            }),
            ("Vec<&str>", || {
                QueryBuilder::new()
                    .or(|c| c.and("field", Op::ANY_OF, vec!["a", "b", "c"]))
                    .build()
            }),
        ];

        for (type_name, build_fn) in test_cases {
            let query = build_fn();
            assert_eq!(
                query.conjunctions().len(),
                1,
                "Failed for type: {}",
                type_name
            );
            assert_eq!(
                query.conjunctions()[0].conditions().len(),
                1,
                "Failed for type: {}",
                type_name
            );
        }
    }

    // ==================== Field Name Edge Cases ====================

    #[test]
    fn test_builder_field_name_edge_cases() {
        let test_cases: Vec<(&str, &str)> = vec![
            ("simple", "age"),
            ("underscore", "user_name"),
            ("camelCase", "userName"),
            ("with numbers", "field123"),
            ("single char", "x"),
            ("unicode", "名前"),
            ("emoji", "🎉"),
            ("dots (nested)", "user.address.city"),
            ("spaces", "field with spaces"),
            ("empty string", ""),
        ];

        for (name, field_name) in test_cases {
            let query = QueryBuilder::new()
                .or(|c| c.and(field_name, Op::EQ, 1))
                .build();

            assert_eq!(
                query.conjunctions()[0].conditions()[0].field_name(),
                field_name,
                "Failed for field name case: {}",
                name
            );
        }
    }

    // ==================== Condition Content Verification ====================

    #[test]
    fn test_builder_condition_content() {
        // Test integer condition
        let query = QueryBuilder::new()
            .or(|c| c.and("age", Op::GT, 18i64))
            .build();
        let cond = &query.conjunctions()[0].conditions()[0];
        assert_eq!(cond.field_name(), "age");
        assert_eq!(cond.operator(), &Op::GT);
        assert_eq!(cond.value(), &Value::Int(18));

        // Test string condition
        let query = QueryBuilder::new()
            .or(|c| c.and("name", Op::EQ, "Alice"))
            .build();
        let cond = &query.conjunctions()[0].conditions()[0];
        assert_eq!(cond.field_name(), "name");
        assert_eq!(cond.operator(), &Op::EQ);
        assert_eq!(cond.value(), &Value::from("Alice"));

        // Test bool condition
        let query = QueryBuilder::new()
            .or(|c| c.and("active", Op::NE, false))
            .build();
        let cond = &query.conjunctions()[0].conditions()[0];
        assert_eq!(cond.field_name(), "active");
        assert_eq!(cond.operator(), &Op::NE);
        assert_eq!(cond.value(), &Value::Bool(false));

        // Test multiple conditions preserve order
        let query = QueryBuilder::new()
            .or(|c| {
                c.and("a", Op::EQ, 1i64)
                    .and("b", Op::GT, 2i64)
                    .and("c", Op::LT, 3i64)
            })
            .build();
        let conditions = query.conjunctions()[0].conditions();
        assert_eq!(conditions[0].field_name(), "a");
        assert_eq!(conditions[1].field_name(), "b");
        assert_eq!(conditions[2].field_name(), "c");
    }

    // ==================== Custom Operator Tests ====================

    #[test]
    fn test_builder_with_custom_ops() {
        use crate::{DnfEvaluable, FieldInfo};

        // Define test struct
        struct TestData {
            age: i64,
            score: i64,
        }

        impl DnfEvaluable for TestData {
            fn evaluate_field(&self, field_name: &str, operator: &Op, value: &Value) -> bool {
                use crate::DnfField;
                match field_name {
                    "age" => self.age.evaluate(operator, value),
                    "score" => self.score.evaluate(operator, value),
                    _ => false,
                }
            }

            fn field_value(&self, field_name: &str) -> Option<Value> {
                match field_name {
                    "age" => Some(Value::Int(self.age)),
                    "score" => Some(Value::Int(self.score)),
                    _ => None,
                }
            }

            fn fields() -> impl Iterator<Item = FieldInfo> {
                [FieldInfo::new("age", "i64"), FieldInfo::new("score", "i64")].into_iter()
            }
        }

        // Test with_custom_ops using registry
        let mut registry = OpRegistry::new();
        registry.register(
            "IS_ADULT",
            true,
            |field, _| matches!(field, Value::Int(n) if *n >= 18),
        );

        let query = DnfQuery::builder()
            .with_custom_ops(registry)
            .or(|c| c.and("age", Op::custom("IS_ADULT"), Value::None))
            .build();

        let adult = TestData {
            age: 25,
            score: 100,
        };
        let child = TestData { age: 10, score: 90 };

        assert!(query.evaluate(&adult), "Adult should match IS_ADULT");
        assert!(!query.evaluate(&child), "Child should not match IS_ADULT");

        // Test with_custom_op (single operator)
        let query = DnfQuery::builder()
            .with_custom_op(
                "HIGH_SCORE",
                false,
                |field, query| matches!((field, query), (Value::Int(f), Value::Int(q)) if f >= q),
            )
            .or(|c| c.and("score", Op::custom("HIGH_SCORE"), 95))
            .build();

        assert!(
            query.evaluate(&adult),
            "Adult with score 100 should match HIGH_SCORE >= 95"
        );
        assert!(
            !query.evaluate(&child),
            "Child with score 90 should not match HIGH_SCORE >= 95"
        );

        // Test multiple custom operators
        let query = DnfQuery::builder()
            .with_custom_op(
                "IS_ADULT",
                false,
                |field, _| matches!(field, Value::Int(n) if *n >= 18),
            )
            .with_custom_op(
                "HIGH_SCORE",
                false,
                |field, query| matches!((field, query), (Value::Int(f), Value::Int(q)) if f >= q),
            )
            .or(|c| c.and("age", Op::custom("IS_ADULT"), Value::None))
            .or(|c| c.and("score", Op::custom("HIGH_SCORE"), 95))
            .build();

        assert!(
            query.evaluate(&adult),
            "Adult should match (adult OR high score)"
        );
        assert!(
            !query.evaluate(&child),
            "Child should not match (adult OR high score)"
        );

        // Test custom ops with standard ops
        let query = DnfQuery::builder()
            .with_custom_op(
                "IS_ADULT",
                false,
                |field, _| matches!(field, Value::Int(n) if *n >= 18),
            )
            .or(|c| {
                c.and("age", Op::custom("IS_ADULT"), Value::None)
                    .and("score", Op::GT, 80)
            })
            .build();

        let young_high_scorer = TestData { age: 16, score: 95 };

        assert!(
            query.evaluate(&adult),
            "Adult with score 100 should match (IS_ADULT AND score > 80)"
        );
        assert!(
            !query.evaluate(&young_high_scorer),
            "Young high scorer should not match (IS_ADULT AND score > 80)"
        );
    }

    // ==================== Parser Integration (feature-gated) ====================

    #[cfg(feature = "parser")]
    mod parser_tests {
        use super::*;
        use crate::{DnfEvaluable, FieldInfo, Op, Value};

        struct TestUser {
            age: u32,
            name: String,
            active: bool,
        }

        impl DnfEvaluable for TestUser {
            fn evaluate_field(&self, field_name: &str, operator: &Op, value: &Value) -> bool {
                use crate::DnfField;
                match field_name {
                    "age" => self.age.evaluate(operator, value),
                    "name" => self.name.evaluate(operator, value),
                    "active" => self.active.evaluate(operator, value),
                    _ => false,
                }
            }

            fn fields() -> impl Iterator<Item = FieldInfo> {
                [
                    FieldInfo::new("age", "u32"),
                    FieldInfo::new("name", "String"),
                    FieldInfo::new("active", "bool"),
                ]
                .into_iter()
            }
        }

        #[test]
        fn test_from_query() {
            let test_cases = vec![
                ("age > 18", 1, vec![1]),
                ("age > 18 AND name == \"Alice\"", 1, vec![2]),
                ("age > 18 OR active == true", 2, vec![1, 1]),
                (
                    "(age > 18 AND name == \"Alice\") OR active == true",
                    2,
                    vec![2, 1],
                ),
            ];

            for (query_str, expected_conj, expected_conds) in test_cases {
                let query = QueryBuilder::from_query::<TestUser>(query_str)
                    .unwrap_or_else(|e| panic!("Failed to parse '{}': {:?}", query_str, e));

                assert_eq!(
                    query.conjunctions().len(),
                    expected_conj,
                    "Conjunction count mismatch for: {}",
                    query_str
                );

                for (i, &expected_count) in expected_conds.iter().enumerate() {
                    assert_eq!(
                        query.conjunctions()[i].conditions().len(),
                        expected_count,
                        "Condition count mismatch for '{}' conjunction {}",
                        query_str,
                        i
                    );
                }
            }
        }

        #[test]
        fn test_from_query_errors() {
            let error_cases = vec![
                ("unknown_field > 18", "unknown field"),
                ("age > \"not a number\"", "type mismatch"),
                ("age >", "incomplete expression"),
                ("", "empty query"),
            ];

            for (query_str, desc) in error_cases {
                let result = QueryBuilder::from_query::<TestUser>(query_str);
                assert!(
                    result.is_err(),
                    "Expected error for '{}' ({}), got: {:?}",
                    query_str,
                    desc,
                    result
                );
            }
        }
    }

    // ==================== Builder Validate Tests ====================

    mod validate_tests {
        use super::*;
        use crate::{DnfEvaluable, FieldInfo, FieldKind};

        struct TestDoc {
            title: String,
            count: u32,
        }

        impl DnfEvaluable for TestDoc {
            fn evaluate_field(&self, field_name: &str, operator: &Op, value: &Value) -> bool {
                use crate::DnfField;
                match field_name {
                    "title" => self.title.evaluate(operator, value),
                    "count" => self.count.evaluate(operator, value),
                    _ => false,
                }
            }

            fn fields() -> impl Iterator<Item = FieldInfo> {
                [
                    FieldInfo::new("title", "String"),
                    FieldInfo::new("count", "u32"),
                ]
                .into_iter()
            }
        }

        #[test]
        fn test_builder_validate_fields() {
            // (field, expected_ok, description)
            let test_cases: Vec<(&str, bool, &str)> = vec![
                ("title", true, "valid field"),
                ("count", true, "valid field"),
                ("unknown", false, "unknown field"),
                ("titl", false, "typo in field"),
            ];

            for (field, expected_ok, desc) in test_cases {
                let result = QueryBuilder::new()
                    .or(|c| c.and(field, Op::EQ, "test"))
                    .validate::<TestDoc>();

                assert_eq!(result.is_ok(), expected_ok, "Failed: {}", desc);
            }
        }

        #[test]
        fn test_builder_validate_custom_ops() {
            // (has_registration, expected_ok, description)
            let test_cases: Vec<(bool, bool, &str)> = vec![
                (true, true, "registered custom op"),
                (false, false, "unregistered custom op"),
            ];

            for (has_registration, expected_ok, desc) in test_cases {
                let mut builder = QueryBuilder::new();

                if has_registration {
                    builder = builder.with_custom_op("CUSTOM", true, |_, _| true);
                }

                let result = builder
                    .or(|c| c.and("title", Op::custom("CUSTOM"), Value::None))
                    .validate::<TestDoc>();

                assert_eq!(result.is_ok(), expected_ok, "Failed: {}", desc);
            }
        }

        #[test]
        fn test_builder_validate_is_terminal() {
            // `validate` returns a `Validated` builder whose only continuation is
            // `build`, so conditions cannot be added after validation.
            let query = QueryBuilder::new()
                .or(|c| c.and("title", Op::EQ, "test"))
                .validate::<TestDoc>()
                .expect("should validate")
                .build();

            assert_eq!(query.conjunctions().len(), 1);
        }

        #[test]
        fn test_builder_validate_map_target_on_non_map() {
            // Map target on non-map field should fail
            let result = QueryBuilder::new()
                .or(|c| c.and("title", Op::EQ, Value::at_key("k", "v")))
                .validate::<TestDoc>();

            assert!(result.is_err());
            match result.unwrap_err() {
                crate::DnfError::InvalidMapTarget {
                    field_name,
                    field_kind,
                } => {
                    assert_eq!(&*field_name, "title");
                    assert_eq!(field_kind, FieldKind::Scalar);
                }
                err => panic!("Expected InvalidMapTarget, got {:?}", err),
            }
        }

        #[test]
        fn test_builder_or_query() {
            // (query1_conjs, query2_conjs, expected_total)
            let test_cases: Vec<(usize, usize, usize)> = vec![
                (1, 1, 2), // 1 + 1 = 2
                (2, 1, 3), // 2 + 1 = 3
                (0, 2, 2), // 0 + 2 = 2
                (3, 0, 3), // 3 + 0 = 3
            ];

            for (q1_count, q2_count, expected) in test_cases {
                let mut builder1 = QueryBuilder::new();
                for i in 0..q1_count {
                    builder1 = builder1.or(|c| c.and(format!("field{}", i), Op::EQ, i as i64));
                }

                let mut builder2 = QueryBuilder::new();
                for i in 0..q2_count {
                    builder2 =
                        builder2.or(|c| c.and(format!("other{}", i), Op::EQ, (i + 10) as i64));
                }
                let query2 = builder2.build();

                let combined = builder1.or_query(query2).build();

                assert_eq!(
                    combined.conjunctions().len(),
                    expected,
                    "Failed: {} + {} = {}",
                    q1_count,
                    q2_count,
                    expected
                );
            }
        }

        #[test]
        fn test_builder_empty_conjunction_is_always_true() {
            // An empty OR clause is always-true and is kept by build(), so
            // "A OR TRUE" stays TRUE instead of degenerating to A.
            let doc = TestDoc {
                title: "t".into(),
                count: 1,
            };

            let query = QueryBuilder::new()
                .or(|c| c.and("count", Op::GT, 100))
                .or(|c| c)
                .build();
            assert!(query.is_always_true());
            assert!(query.evaluate(&doc));

            let always_true = QueryBuilder::new().or(|c| c).build();
            assert!(always_true.is_always_true());
            assert!(always_true.evaluate(&doc));

            // A query with no OR clauses at all is still always-false.
            let empty = QueryBuilder::new().build();
            assert!(empty.is_always_false());
            assert!(!empty.evaluate(&doc));
        }

        #[test]
        fn test_builder_or_query_keeps_always_true() {
            let always_true = QueryBuilder::new().or(|c| c).build();
            let doc = TestDoc {
                title: "t".into(),
                count: 1,
            };

            let query = QueryBuilder::new()
                .or(|c| c.and("count", Op::GT, 100))
                .or_query(always_true)
                .build();

            assert!(query.is_always_true());
            assert!(query.evaluate(&doc));
        }

        #[test]
        fn test_builder_or_query_with_validate() {
            // Chain: or().or_query().validate().build()
            let parsed = QueryBuilder::new()
                .or(|c| c.and("count", Op::GT, 0))
                .build();

            let query = QueryBuilder::new()
                .or(|c| c.and("title", Op::EQ, "test"))
                .or_query(parsed)
                .validate::<TestDoc>()
                .expect("should validate")
                .build();

            assert_eq!(query.conjunctions().len(), 2);
        }
    }

    // ==================== Merge Tests ====================

    mod merge_tests {
        use super::*;

        #[test]
        fn test_query_merge() {
            // (q1_conjs, q2_conjs, expected_total)
            let test_cases: Vec<(usize, usize, usize)> =
                vec![(1, 1, 2), (2, 3, 5), (0, 1, 1), (1, 0, 1)];

            for (q1_count, q2_count, expected) in test_cases {
                let mut builder1 = QueryBuilder::new();
                for i in 0..q1_count {
                    builder1 = builder1.or(|c| c.and(format!("a{}", i), Op::EQ, i as i64));
                }
                let q1 = builder1.build();

                let mut builder2 = QueryBuilder::new();
                for i in 0..q2_count {
                    builder2 = builder2.or(|c| c.and(format!("b{}", i), Op::EQ, i as i64));
                }
                let q2 = builder2.build();

                let merged = q1.merge(q2);

                assert_eq!(
                    merged.conjunctions().len(),
                    expected,
                    "Failed: {} + {} = {}",
                    q1_count,
                    q2_count,
                    expected
                );
            }
        }

        #[test]
        fn test_query_merge_preserves_custom_ops() {
            let q1 = QueryBuilder::new()
                .with_custom_op("OP1", true, |_, _| true)
                .or(|c| c.and("x", Op::custom("OP1"), Value::None))
                .build();

            let q2 = QueryBuilder::new()
                .with_custom_op("OP2", true, |_, _| false)
                .or(|c| c.and("y", Op::custom("OP2"), Value::None))
                .build();

            let merged = q1.merge(q2);

            assert!(merged.has_custom_op("OP1"));
            assert!(merged.has_custom_op("OP2"));
        }
    }
}
