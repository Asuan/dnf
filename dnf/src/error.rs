use std::borrow::Cow;
use thiserror::Error;

/// Renders an optional position as ` at position N`, or an empty borrowed
/// string when `None` (no allocation on the evaluation-time path).
fn position_suffix(position: Option<usize>) -> Cow<'static, str> {
    position.map_or(Cow::Borrowed(""), |p| {
        Cow::Owned(format!(" at position {p}"))
    })
}

/// Renders ` at position N near `…`` for parser-error Display strings.
#[cfg(feature = "parser")]
fn format_location(position: usize, input: &str) -> String {
    format!(
        " at position {} near `{}`",
        position,
        get_context(input, position)
    )
}

/// Renders the location of a [`DnfError::TypeMismatch`] for Display.
///
/// With the source query known (parse-time), reports the spot SQL-style as
/// ` near `…``. Otherwise falls back to ` at position N` (or nothing), as for
/// evaluation-time mismatches.
#[cfg(feature = "parser")]
fn near_suffix(position: Option<usize>, input: Option<&str>) -> Cow<'static, str> {
    match (position, input) {
        (Some(pos), Some(src)) => Cow::Owned(format!(" near `{}`", get_context(src, pos))),
        _ => position_suffix(position),
    }
}

/// Renders the location as ` at position N` (or nothing); no query text to quote
/// without the `parser` feature.
#[cfg(not(feature = "parser"))]
fn near_suffix(position: Option<usize>, _input: Option<&str>) -> Cow<'static, str> {
    position_suffix(position)
}

/// Extracts a ~40-char snippet around `position`, with ellipses when truncated.
#[cfg(feature = "parser")]
fn get_context(input: &str, position: usize) -> String {
    let len = input.len();

    // Clamp the byte offset and snap the ±20-byte window to char boundaries so
    // slicing never splits a code point.
    let pos = position.min(len);
    let mut start = pos.saturating_sub(20);
    while start < pos && !input.is_char_boundary(start) {
        start += 1;
    }
    let mut end = (pos + 20).min(len);
    while end > pos && !input.is_char_boundary(end) {
        end -= 1;
    }

    let mut snippet = String::new();
    if start > 0 {
        snippet.push_str("...");
    }
    snippet.push_str(&input[start..end]);
    if end < len {
        snippet.push_str("...");
    }
    snippet
}

/// The error type returned by all fallible DNF operations.
///
/// Covers builder/evaluation errors (unknown fields, type mismatches, unregistered
/// custom operators, invalid map targets) and, with the `parser` feature, parser
/// errors.
///
/// # Examples
///
/// ```
/// # #[cfg(feature = "derive")]
/// # {
/// use dnf::{DnfEvaluable, DnfError, DnfQuery, Op};
///
/// #[derive(DnfEvaluable)]
/// struct User { age: u32 }
///
/// let err = DnfQuery::builder()
///     .or(|c| c.and("unknown", Op::EQ, 1))
///     .validate::<User>()
///     .unwrap_err();
///
/// assert!(matches!(err, DnfError::UnknownField { .. }));
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Error)]
#[non_exhaustive]
pub enum DnfError {
    /// A value's type does not match what the field or operator expected.
    ///
    /// `position` is `Some` for parse-time errors and `None` for evaluation-time
    /// ones. When `input` is also present the message points at the offending text
    /// SQL-style (`… near `[1, "x"]``).
    #[error(
        "Type mismatch for field '{field}': expected {expected}, got {actual}{}",
        near_suffix(*position, input.as_deref())
    )]
    TypeMismatch {
        /// The field whose value triggered the mismatch.
        field: Box<str>,
        /// The expected type, as a human-readable string.
        expected: Box<str>,
        /// The actual type, as a human-readable string.
        actual: Box<str>,
        /// Byte offset into the source query, when known.
        position: Option<usize>,
        /// The original query string, for the ` near `…`` snippet. `Some` for
        /// parse-time errors; `None` otherwise.
        input: Option<Box<str>>,
    },
    /// A query references a field name that does not exist on the target type.
    #[error("Unknown field '{field_name}'{}", position_suffix(*position))]
    UnknownField {
        /// The unknown field name as it appeared in the query.
        field_name: Box<str>,
        /// Byte offset of the field name in the source query, when known.
        ///
        /// `Some` for parse-time errors; `None` for builder/evaluation-time ones.
        position: Option<usize>,
    },
    /// A map-targeted value (such as
    /// [`Value::AtKey`](crate::Value::AtKey)) was applied to a non-map field.
    #[error("Map target (AtKey/Keys/Values) used with non-map field '{field_name}' (kind: {field_kind})")]
    InvalidMapTarget {
        /// The name of the field that received the map-targeted value.
        field_name: Box<str>,
        /// The actual kind of the field.
        field_kind: crate::FieldKind,
    },
    /// A map field was queried without a map target (a whole map cannot equal a scalar).
    #[error("Map field '{field_name}' requires a map target (@keys, @values, or [\"key\"])")]
    MissingMapTarget {
        /// The name of the map field that lacked a target.
        field_name: Box<str>,
    },
    /// A query uses a custom operator not registered on its [`OpRegistry`](crate::OpRegistry).
    #[error("Custom operator '{operator_name}' is not registered in the operator registry")]
    UnregisteredCustomOp {
        /// The name of the unregistered operator.
        operator_name: Box<str>,
    },

    // ---- Parser errors (feature = "parser"): lexer and grammar failures. ----
    /// The parser encountered a token that did not match the grammar.
    #[cfg(feature = "parser")]
    #[error("Expected {expected}, found {found}{}", format_location(*position, input))]
    UnexpectedToken {
        /// Description of what the parser expected.
        expected: String,
        /// Description of what the parser found instead.
        found: String,
        /// Byte offset of the offending token.
        position: usize,
        /// The original query string, kept for diagnostic context.
        input: String,
    },
    /// A numeric literal could not be parsed.
    #[cfg(feature = "parser")]
    #[error("Invalid number '{value}'{}", format_location(*position, input))]
    InvalidNumber {
        /// The literal text that failed to parse.
        value: String,
        /// Byte offset of the literal.
        position: usize,
        /// The original query string.
        input: String,
    },
    /// A string literal was not closed.
    #[cfg(feature = "parser")]
    #[error("Unterminated string{}", format_location(*position, input))]
    UnterminatedString {
        /// Byte offset where the string literal began.
        position: usize,
        /// The original query string.
        input: String,
    },
    /// The query string was empty or whitespace only.
    #[cfg(feature = "parser")]
    #[error("Query string is empty")]
    EmptyQuery,
    /// The parser ran out of input while expecting more tokens.
    #[cfg(feature = "parser")]
    #[error("Unexpected end of input{}", format_location(*position, input))]
    UnexpectedEof {
        /// Byte offset at which input ended (typically `input.len()`).
        position: usize,
        /// The original query string.
        input: String,
    },
    /// An unsupported escape sequence appeared inside a string literal.
    #[cfg(feature = "parser")]
    #[error("Invalid escape sequence '{escape}'{}", format_location(*position, input))]
    InvalidEscape {
        /// The escape sequence that was rejected (e.g. `\\x`).
        escape: String,
        /// Byte offset of the escape sequence.
        position: usize,
        /// The original query string.
        input: String,
    },
}

#[cfg(test)]
#[cfg(feature = "parser")]
mod parser_error_tests {
    use super::*;

    struct ErrorFormatCase {
        desc: &'static str,
        error: DnfError,
        expected_substrings: Vec<&'static str>,
    }

    #[test]
    fn test_error_format() {
        let long_query = "a".repeat(50) + " > 18 AND invalid_token";

        let cases = vec![
            ErrorFormatCase {
                desc: "unexpected token",
                error: DnfError::UnexpectedToken {
                    expected: "operator".to_string(),
                    found: "identifier 'foo'".to_string(),
                    position: 10,
                    input: "age > 18 AND foo country == \"US\"".to_string(),
                },
                expected_substrings: vec![
                    "at position 10",
                    "near `",
                    "Expected operator",
                    "found identifier 'foo'",
                ],
            },
            ErrorFormatCase {
                desc: "invalid number",
                error: DnfError::InvalidNumber {
                    value: "123abc".to_string(),
                    position: 6,
                    input: "age > 123abc".to_string(),
                },
                expected_substrings: vec!["Invalid number '123abc'", "at position 6"],
            },
            ErrorFormatCase {
                desc: "unterminated string",
                error: DnfError::UnterminatedString {
                    position: 9,
                    input: r#"name == "unclosed string"#.to_string(),
                },
                expected_substrings: vec!["Unterminated string", "at position 9"],
            },
            ErrorFormatCase {
                desc: "invalid escape",
                error: DnfError::InvalidEscape {
                    escape: "\\x".to_string(),
                    position: 15,
                    input: r#"name == "test\xfail""#.to_string(),
                },
                expected_substrings: vec!["Invalid escape sequence '\\x'", "at position 15"],
            },
            ErrorFormatCase {
                desc: "context truncated with ellipsis",
                error: DnfError::UnexpectedToken {
                    expected: "value".to_string(),
                    found: "identifier".to_string(),
                    position: 60,
                    input: long_query,
                },
                expected_substrings: vec!["...", "at position 60"],
            },
            ErrorFormatCase {
                desc: "empty query",
                error: DnfError::EmptyQuery,
                expected_substrings: vec!["Query string is empty"],
            },
            ErrorFormatCase {
                desc: "unexpected EOF",
                error: DnfError::UnexpectedEof {
                    position: 8,
                    input: "age > 18".to_string(),
                },
                expected_substrings: vec!["Unexpected end of input", "at position 8"],
            },
        ];

        for case in cases {
            let msg = case.error.to_string();
            for substring in &case.expected_substrings {
                assert!(
                    msg.contains(substring),
                    "case '{}': expected substring '{}' in message, got: {}",
                    case.desc,
                    substring,
                    msg
                );
            }
        }
    }

    #[test]
    fn test_get_context() {
        type Validator = Box<dyn Fn(&str) -> bool>;
        let cases: Vec<(&'static str, String, usize, Validator)> = vec![
            (
                "short input fits without ellipses",
                "age > 18".to_string(),
                5,
                Box::new(|c: &str| c == "age > 18"),
            ),
            (
                "position at start has no leading ellipsis",
                "this is a long query string".to_string(),
                0,
                Box::new(|c: &str| !c.starts_with("...")),
            ),
            (
                "position at end has no trailing ellipsis",
                "this is a long query string".to_string(),
                "this is a long query string".len() - 1,
                Box::new(|c: &str| !c.ends_with("...")),
            ),
            (
                "multi-byte input with byte position past char count does not panic",
                "я".repeat(25),
                50,
                Box::new(|c: &str| !c.is_empty()),
            ),
        ];

        for (desc, input, position, validator) in cases {
            let context = get_context(&input, position);
            assert!(
                validator(&context),
                "case '{}': context did not satisfy validator, got: '{}'",
                desc,
                context
            );
        }
    }
}

#[cfg(test)]
mod evaluation_display_tests {
    use super::*;

    /// Regression test for the `Cow`-returning suffix path: evaluation-time
    /// errors (`position: None`) must render with no trailing position text,
    /// with no empty artifact, on either suffix helper.
    #[test]
    fn test_position_suffix_none_renders_nothing() {
        assert_eq!(position_suffix(None), "");
        assert_eq!(position_suffix(Some(7)), " at position 7");

        let err = DnfError::UnknownField {
            field_name: "nonexistent".into(),
            position: None,
        };
        assert_eq!(err.to_string(), "Unknown field 'nonexistent'");

        let err = DnfError::TypeMismatch {
            field: "age".into(),
            expected: "u32".into(),
            actual: "String".into(),
            position: None,
            input: None,
        };
        assert_eq!(
            err.to_string(),
            "Type mismatch for field 'age': expected u32, got String"
        );
    }
}
