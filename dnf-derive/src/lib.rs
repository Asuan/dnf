//! Procedural macro for `#[derive(DnfEvaluable)]`.
//!
//! Generates a `DnfEvaluable` implementation for a struct with named fields,
//! delegating field evaluation to `dnf::DnfField`. See the macro documentation
//! for supported field types and `#[dnf(...)]` attributes.

use proc_macro::TokenStream;
use quote::quote;
use syn::{parse_macro_input, Data, DeriveInput, Field, Fields};

/// Primitive type names recognized by the derive macro. Each has `From<&T>` for `Value` and a
/// `DnfField` impl.
const PRIMITIVES: &[&str] = &[
    "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64", "bool",
    "String",
];

/// Derives `DnfEvaluable` for a struct with named fields.
///
/// The generated impl dispatches on field name, delegating to each field type's `DnfField` impl. It
/// supports nested access via dot notation, map targets (`@keys` / `@values`), and per-field
/// `#[dnf(...)]` attributes.
///
/// # Supported field types
///
/// - Primitives: `i8`–`i64`, `u8`–`u64`, `f32`, `f64`, `bool`, `String`, `Cow<str>`.
/// - Collections: `Vec<T>`, `HashSet<T>` where `T` is a primitive.
/// - Maps: `HashMap<String, V>`, `BTreeMap<String, V>` where `V` is a primitive or `DnfEvaluable`
///   struct.
/// - Options: `Option<T>` where `T` is any supported type.
/// - User types implementing `DnfField` (or `DnfEvaluable` for nested structs).
///
/// For computed fields, implement `DnfEvaluable` manually.
///
/// # Attributes
///
/// - `#[dnf(skip)]` — exclude the field from queries.
/// - `#[dnf(rename = "name")]` — expose the field under a different name in queries.
/// - `#[dnf(nested)]` — force nested-access dispatch (auto-detected for non-primitive types).
/// - `#[dnf(iter)]` or `#[dnf(iter = "method")]` — use a custom iterator for collection queries.
///
/// # Nested access
///
/// Non-primitive fields are queried with dot notation, e.g. `address.city == "Boston"`.
///
/// - `Vec<T>`: `items.field` matches if any item satisfies the predicate.
/// - `HashMap<K, V>`: `map.@keys`, `map.@values.field`, `map.["key"].field`.
///
/// # Examples
///
/// ```
/// use dnf::{DnfEvaluable, DnfQuery, Op};
///
/// #[derive(DnfEvaluable)]
/// struct User {
///     age: u32,
///     name: String,
/// }
///
/// let query = DnfQuery::builder()
///     .or(|c| c.and("age", Op::GT, 18).and("name", Op::CONTAINS, "Al"))
///     .build();
///
/// let alice = User { age: 25, name: "Alice".into() };
/// assert!(query.evaluate(&alice));
/// ```
#[proc_macro_derive(DnfEvaluable, attributes(dnf))]
pub fn derive_dnf_evaluable(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    let name = &input.ident;

    let fields = match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => &fields.named,
            _ => {
                return syn::Error::new_spanned(
                    &input,
                    "DnfEvaluable can only be derived for structs with named fields",
                )
                .to_compile_error()
                .into();
            }
        },
        _ => {
            return syn::Error::new_spanned(&input, "DnfEvaluable can only be derived for structs")
                .to_compile_error()
                .into();
        }
    };

    let mut match_arms = Vec::new();
    for field in fields {
        match generate_field_match_arm(field) {
            Ok(Some(arm)) => match_arms.push(arm),
            Ok(None) => {}
            Err(err) => return err.to_compile_error().into(),
        }
    }

    // Presence arms (`field == null`) for `Option<..>` nested fields: a bare name never reaches
    // dotted dispatch.
    let presence_arms = fields.iter().filter_map(generate_presence_match_arm);

    let nested_match_arms = fields.iter().filter_map(generate_nested_field_match_arm);

    // Dotted dispatch for maps of primitives: not "nested" types but still need map syntax.
    let plain_map_arms = fields.iter().filter_map(generate_plain_map_match_arm);

    let field_infos = fields.iter().filter_map(generate_field_info);

    let field_value_arms = fields.iter().filter_map(generate_field_value_arm);

    let validate_path_arms = fields.iter().filter_map(generate_validate_field_path_arm);

    let expanded = quote! {
        impl ::dnf::DnfEvaluable for #name {
            fn evaluate_field(
                &self,
                field_name: &str,
                operator: &::dnf::Op,
                value: &::dnf::Value
            ) -> bool {
                match field_name {
                    #(#match_arms)*
                    #(#presence_arms)*
                    _ => {
                        // Nested field access (field.subfield.subsubfield).
                        if let Some(dot_pos) = field_name.find('.') {
                            let (outer, inner) = field_name.split_at(dot_pos);
                            let inner = &inner[1..]; // Skip the dot
                            match outer {
                                #(#nested_match_arms)*
                                #(#plain_map_arms)*
                                _ => false,
                            }
                        } else {
                            false
                        }
                    }
                }
            }

            fn field_value(&self, field_name: &str) -> Option<::dnf::Value> {
                match field_name {
                    #(#field_value_arms)*
                    _ => None,
                }
            }

            fn fields() -> impl Iterator<Item = ::dnf::FieldInfo> {
                [
                    #(#field_infos),*
                ].into_iter()
            }

            fn validate_field_path(path: &str) -> Option<::dnf::FieldKind> {
                if let Some(dot) = path.find('.') {
                    let (head, tail) = path.split_at(dot);
                    let tail = &tail[1..];
                    match head {
                        #(#validate_path_arms)*
                        // No arm: the head has no legal sub-path; reject the dotted path.
                        _ => None,
                    }
                } else {
                    <Self as ::dnf::DnfEvaluable>::fields()
                        .find(|f| f.name() == path)
                        .map(|f| f.kind())
                }
            }
        }
    };

    TokenStream::from(expanded)
}

/// Generates a match arm for a field.
fn generate_field_match_arm(field: &Field) -> syn::Result<Option<proc_macro2::TokenStream>> {
    let field_name = match field.ident.as_ref() {
        Some(name) => name,
        None => return Ok(None),
    };
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return Ok(None);
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");

    // Skip nested fields (handled by generate_nested_field_match_arm); #[dnf(iter)] fields are
    // iterator collections, not nested.
    let has_iter = get_iter_attribute(field).is_some();
    if has_nested_attribute(field) || (!has_iter && is_nested_type(&type_str)) {
        return Ok(None);
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    let value_conversion = generate_value_conversion(field, field_name, field_type)?;

    Ok(Some(quote! {
        #query_name => #value_conversion,
    }))
}

/// Generates a `field_value` match arm for custom operator support.
///
/// Only emitted for types with a `From<&T>` impl for `Value`.
fn generate_field_value_arm(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");

    // Custom ops don't apply to nested access.
    let has_iter = get_iter_attribute(field).is_some();
    if has_nested_attribute(field) || (!has_iter && is_nested_type(&type_str)) {
        return None;
    }

    // Whitelist types known to have From<&T> for Value.
    if !is_value_convertible(&type_str) {
        return None;
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    let value_conversion = if type_str.starts_with("Option<") {
        // Option<T>: None maps to Value::None.
        quote! {
            match &self.#field_name {
                Some(v) => Some(::dnf::Value::from(v)),
                None => Some(::dnf::Value::None),
            }
        }
    } else {
        quote! {
            Some(::dnf::Value::from(&self.#field_name))
        }
    };

    Some(quote! {
        #query_name => #value_conversion,
    })
}

/// Returns `true` if a leaf type can be converted to `Value` via `From<&T>`.
fn is_scalar_value_convertible(type_str: &str) -> bool {
    if PRIMITIVES.contains(&type_str) {
        return true;
    }
    if type_str.starts_with('&') && type_str.ends_with("str") {
        return true;
    }
    if type_str.starts_with("Cow<") && type_str.contains("str") {
        return true;
    }
    type_str == "Box<str>"
}

/// Returns the inner type of a single-argument generic such as `Vec<T>`.
fn generic_inner<'a>(type_str: &'a str, name: &str) -> Option<&'a str> {
    let prefix = format!("{name}<");
    type_str
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_suffix('>'))
}

/// Returns `true` if a type can be converted to `Value` via `From<&T>`.
///
/// Mirrors the `From<&T>` impls in `dnf/src/value.rs`; collections reuse the
/// scalar classification so every evaluable field also exposes `field_value`.
fn is_value_convertible(type_str: &str) -> bool {
    if is_scalar_value_convertible(type_str) {
        return true;
    }
    if let Some(inner) = generic_inner(type_str, "Vec") {
        return is_scalar_value_convertible(inner);
    }
    if let Some(inner) = generic_inner(type_str, "HashSet") {
        // f32/f64 aren't Hash, so no HashSet.
        return is_scalar_value_convertible(inner) && inner != "f32" && inner != "f64";
    }
    if let Some(inner) = generic_inner(type_str, "Option") {
        return is_value_convertible(inner);
    }
    false
}

/// Returns `true` if a type needs nested field access (collection/map of a non-primitive type).
///
/// Custom scalar types use `DnfField::evaluate()` directly and are not nested.
fn is_nested_type(type_str: &str) -> bool {
    // Vec<T> of nested struct.
    if type_str.starts_with("Vec<") {
        if let Some(inner) = type_str
            .strip_prefix("Vec<")
            .and_then(|s| s.strip_suffix(">"))
        {
            return !is_primitive_or_builtin(inner);
        }
    }

    // Option<Vec<T>> of nested struct.
    if type_str.starts_with("Option<Vec<") {
        if let Some(inner) = type_str
            .strip_prefix("Option<Vec<")
            .and_then(|s| s.strip_suffix(">>"))
        {
            return !is_primitive_or_builtin(inner);
        }
    }

    // Map with nested value.
    if is_map_type(type_str) {
        if let Some((_, value_type)) = extract_map_types(type_str) {
            return !is_primitive_or_builtin(&value_type);
        }
    }

    // Option<Map> with nested value.
    if type_str.starts_with("Option<HashMap<") || type_str.starts_with("Option<BTreeMap<") {
        if let Some(inner) = type_str
            .strip_prefix("Option<")
            .and_then(|s| s.strip_suffix(">"))
        {
            if let Some((_, value_type)) = extract_map_types(inner) {
                return !is_primitive_or_builtin(&value_type);
            }
        }
    }

    // Custom scalar types are not nested; they use DnfField::evaluate() directly.
    false
}

/// Returns `true` if a type is a map (`HashMap` or `BTreeMap`).
fn is_map_type(type_str: &str) -> bool {
    type_str.starts_with("HashMap<") || type_str.starts_with("BTreeMap<")
}

/// Extracts the key and value types from `HashMap<K, V>` or `BTreeMap<K, V>`.
///
/// Returns `None` if `type_str` is not a map type.
fn extract_map_types(type_str: &str) -> Option<(String, String)> {
    let inner = type_str
        .strip_prefix("HashMap<")
        .or_else(|| type_str.strip_prefix("BTreeMap<"))?;
    let inner = inner.strip_suffix(">")?;

    // Find the first comma that's not inside angle brackets
    let mut depth = 0;
    let mut comma_pos = None;
    for (i, c) in inner.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                comma_pos = Some(i);
                break;
            }
            _ => {}
        }
    }

    let pos = comma_pos?;
    let key = inner[..pos].trim().to_string();
    let value = inner[pos + 1..].trim().to_string();
    Some((key, value))
}

/// Returns `true` if the key type is string-like (`String`, `&str`, `&'a str`).
fn is_string_key(key_type: &str) -> bool {
    let t = key_type.trim();
    matches!(t, "String" | "str" | "&str")
        // Reference with lifetime: &'static str, &'a str, etc.
        || (t.starts_with("&'") && (t.ends_with("str") || t.ends_with(" str")))
}

/// Walks every `#[dnf(...)]` attribute on `field`, invoking `visit` on each nested meta entry.
///
/// Parse errors are swallowed; the syntax is checked elsewhere. Any `= <expr>` after an entry is
/// consumed even when `visit` ignores it, so a `key = value` entry doesn't stop the walk (e.g.
/// `#[dnf(rename = "secret", skip)]`).
fn for_each_dnf_meta(field: &Field, mut visit: impl FnMut(&syn::meta::ParseNestedMeta<'_>)) {
    for attr in &field.attrs {
        if attr.path().is_ident("dnf") {
            let _ = attr.parse_nested_meta(|meta| {
                visit(&meta);
                if let Ok(value) = meta.value() {
                    let _ = value.parse::<syn::Expr>();
                }
                Ok(())
            });
        }
    }
}

/// Returns `true` if `field` has a `#[dnf(<flag>)]` marker.
fn has_dnf_flag(field: &Field, flag: &str) -> bool {
    let mut found = false;
    for_each_dnf_meta(field, |meta| {
        if meta.path.is_ident(flag) {
            found = true;
        }
    });
    found
}

/// Returns `true` if `field` has `#[dnf(skip)]`.
fn has_skip_attribute(field: &Field) -> bool {
    has_dnf_flag(field, "skip")
}

/// Returns `true` if `field` has `#[dnf(nested)]`.
fn has_nested_attribute(field: &Field) -> bool {
    has_dnf_flag(field, "nested")
}

/// Generates a match arm for nested field access.
///
/// Auto-detects nested types or uses explicit `#[dnf(nested)]`. Supports:
///
/// - Scalar: `address.city` → `self.address.evaluate_field("city", ...)`.
/// - Vec: `addresses.city` → `self.addresses.iter().any(|i| i.evaluate_field("city", ...))`.
/// - HashMap: `branches.@values.city` → iterate values, delegate (explicit `@values` required).
fn generate_nested_field_match_arm(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");

    // #[dnf(iter)] fields are iterator collections, not nested.
    let has_iter = get_iter_attribute(field).is_some();
    if has_iter {
        return None;
    }

    if !has_nested_attribute(field) && !is_nested_type(&type_str) {
        return None;
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    let delegation_code = if type_str.starts_with("Vec<") {
        // Vec<T> nested: the inner field applies the full operator, including
        // inversion, so an inapplicable operator stays false in both directions.
        quote! {{
            if operator.is_inverse() {
                self.#field_name.iter().all(|item| {
                    item.evaluate_field(inner, operator, value)
                })
            } else {
                self.#field_name.iter().any(|item| {
                    item.evaluate_field(inner, operator, value)
                })
            }
        }}
    } else if type_str.starts_with("Option<Vec<") {
        quote! {{
            match &self.#field_name {
                Some(vec) => {
                    if operator.is_inverse() {
                        vec.iter().all(|item| {
                            item.evaluate_field(inner, operator, value)
                        })
                    } else {
                        vec.iter().any(|item| {
                            item.evaluate_field(inner, operator, value)
                        })
                    }
                },
                // Absent behaves like empty: no match, so inverse applies.
                None => operator.is_inverse(),
            }
        }}
    } else if type_str.starts_with("HashMap<") || type_str.starts_with("BTreeMap<") {
        // HashMap with nested values: requires @values.field, @keys, or ["key"].field.
        let body = nested_map_dispatch(quote! { self.#field_name });
        quote! { #body }
    } else if type_str.starts_with("Option<HashMap<") || type_str.starts_with("Option<BTreeMap<") {
        // Option<HashMap> with nested: same explicit syntax.
        let body = nested_map_dispatch(quote! { map });
        quote! {{
            match &self.#field_name {
                Some(map) => { #body },
                // Absent behaves like empty: no match, so inverse applies.
                None => operator.is_inverse(),
            }
        }}
    } else if type_str.starts_with("Option<") {
        // Option<T> scalar nested: delegate with full operator (inner applies inverse itself).
        quote! {
            match &self.#field_name {
                Some(inner_val) => inner_val.evaluate_field(inner, operator, value),
                None => false,
            }
        }
    } else {
        // Scalar nested struct: delegate with full operator (inner applies inverse itself).
        quote! {
            self.#field_name.evaluate_field(inner, operator, value)
        }
    };

    Some(quote! {
        #query_name => #delegation_code,
    })
}

/// Emits a match arm for presence queries (`field == null` / `field != null`) on `Option<..>`
/// nested fields.
///
/// Such fields have no regular direct arm, so without this they fall through to `false`. Only
/// `Option` wrappers are emitted: a non-optional struct is never `null`.
fn generate_presence_match_arm(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");
    if !type_str.starts_with("Option<") {
        return None;
    }

    // Primitive Option<T> is already handled by DnfField::evaluate; only nested/collection need this.
    let has_iter = get_iter_attribute(field).is_some();
    if has_iter {
        return None;
    }
    if !has_nested_attribute(field) && !is_nested_type(&type_str) {
        return None;
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    Some(quote! {
        #query_name => match value {
            ::dnf::Value::None => match operator.base() {
                ::dnf::BaseOperator::Eq => operator.is_inverse() ^ self.#field_name.is_none(),
                _ => false,
            },
            _ => false,
        },
    })
}

/// Emits a dotted-dispatch arm for maps with a primitive value type (`HashMap<String, String>`).
///
/// Only `@keys`, `@values`, and `["key"]` are meaningful here; `@values.field` / `["key"].field`
/// need a nested value type and are handled by `generate_nested_field_match_arm`.
fn generate_plain_map_match_arm(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");

    // Only bare maps of primitives; nested maps and Option wrappers go to
    // generate_nested_field_match_arm.
    if !is_map_type(&type_str) {
        return None;
    }
    if is_nested_type(&type_str) {
        return None;
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    Some(quote! {
        #query_name => {
            if inner == "@keys" {
                operator.any(self.#field_name.keys(), value)
            } else if inner == "@values" {
                operator.any(self.#field_name.values(), value)
            } else if let Some(rest) = inner.strip_prefix("[\"") {
                if let Some(end_bracket) = rest.find("\"]") {
                    let key = &rest[..end_bracket];
                    let after = rest.get(end_bracket + 2..).unwrap_or("").trim_start_matches('.');
                    if after.is_empty() {
                        // Evaluate with the full operator so an inapplicable
                        // operator stays false in both directions. A missing
                        // key behaves like a `null` field.
                        match self.#field_name.get(key) {
                            Some(item) => ::dnf::DnfField::evaluate(item, operator, value),
                            None => ::dnf::DnfField::evaluate(
                                &::dnf::Value::None,
                                operator,
                                value,
                            ),
                        }
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            }
        },
    })
}

/// Emits the runtime dispatch for nested map access (`@values.field`, `@keys`, `["key"].field`).
///
/// `map_expr` is the expression yielding the map (`self.field` or a bound `map` ident); used by
/// bare maps and their `Option` wrappers.
fn nested_map_dispatch(map_expr: proc_macro2::TokenStream) -> proc_macro2::TokenStream {
    quote! {
        if let Some(rest) = inner.strip_prefix("@values.") {
            // The inner field applies the full operator; `all` is the exact
            // complement of `any` for the inverse form, and an inapplicable
            // operator stays false in both directions.
            if operator.is_inverse() {
                #map_expr.values().all(|item| item.evaluate_field(rest, operator, value))
            } else {
                #map_expr.values().any(|item| item.evaluate_field(rest, operator, value))
            }
        } else if inner == "@keys" {
            operator.any(#map_expr.keys(), value)
        } else if inner.starts_with("[\"") {
            if let Some(end_bracket) = inner.find("\"]") {
                if end_bracket < 3 {
                    false
                } else {
                    let key = &inner[2..end_bracket];
                    let rest = inner.get(end_bracket + 2..).unwrap_or("").trim_start_matches('.');
                    if rest.is_empty() {
                        false
                    } else {
                        // Evaluate the tail with the full operator. A missing
                        // key behaves like a `null` field.
                        match #map_expr.get(key) {
                            Some(item) => item.evaluate_field(rest, operator, value),
                            None => ::dnf::DnfField::evaluate(
                                &::dnf::Value::None,
                                operator,
                                value,
                            ),
                        }
                    }
                }
            } else {
                false
            }
        } else {
            false
        }
    }
}

/// Emits a `validate_field_path` arm that validates the tail of a dotted path.
///
/// Covers every field category that can legally be followed by `.`:
///
/// - scalar nested structs (`address.city`) — recurse into the inner type;
/// - `Vec<T>` / `Option<Vec<T>>` of nested structs — recurse into `T`;
/// - maps (`map.@keys`, `map.@values.field`, `map["key"].field`) — validate the target syntax.
///
/// Fields with no legal sub-path return `None` so the caller rejects the dotted path.
fn generate_validate_field_path_arm(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    // `#[dnf(iter)]` fields are iterated wholesale; they expose no sub-paths.
    if get_iter_attribute(field).is_some() {
        return None;
    }

    let type_str = quote!(#field_type).to_string().replace(" ", "");
    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    // Vec<T> / Option<Vec<T>> of nested structs: recurse into the element type.
    if let Some(element_type) = vec_element_type(&type_str) {
        if is_primitive_or_builtin(&element_type) {
            return None;
        }
        let inner_type: syn::Type = syn::parse_str(&element_type).ok()?;
        return Some(quote! {
            #query_name => <#inner_type as ::dnf::DnfEvaluable>::validate_field_path(tail),
        });
    }

    // Map / Option<Map>: validate map target syntax against the value type.
    if let Some(map_str) = map_inner_type_str(&type_str) {
        let (_, value_type) = extract_map_types(map_str)?;
        if is_primitive_or_builtin(&value_type) {
            // Plain map: only `@keys`, `@values`, and `["key"]` are valid.
            return Some(quote! {
                #query_name => {
                    if tail == "@keys" || tail == "@values" {
                        Some(::dnf::FieldKind::Iter)
                    } else if let Some(rest) = tail.strip_prefix("[\"") {
                        if let Some(end) = rest.find("\"]") {
                            let after = rest.get(end + 2..).unwrap_or("").trim_start_matches('.');
                            if after.is_empty() {
                                Some(::dnf::FieldKind::Scalar)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                },
            });
        }

        // Map of nested structs: `@keys`, `@values.field`, `["key"].field`.
        let inner_type: syn::Type = syn::parse_str(&value_type).ok()?;
        return Some(quote! {
            #query_name => {
                if tail == "@keys" {
                    Some(::dnf::FieldKind::Iter)
                } else if let Some(rest) = tail.strip_prefix("@values.") {
                    <#inner_type as ::dnf::DnfEvaluable>::validate_field_path(rest)
                } else if let Some(rest) = tail.strip_prefix("[\"") {
                    if let Some(end) = rest.find("\"]") {
                        let after = rest.get(end + 2..).unwrap_or("").trim_start_matches('.');
                        if after.is_empty() {
                            None
                        } else {
                            <#inner_type as ::dnf::DnfEvaluable>::validate_field_path(after)
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            },
        });
    }

    // Scalar nested struct: only when explicitly marked `#[dnf(nested)]`.
    if !has_nested_attribute(field) {
        return None;
    }
    let inner_type_str = type_str
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix(">"))
        .unwrap_or(&type_str)
        .to_string();
    let inner_type: syn::Type = syn::parse_str(&inner_type_str).ok()?;

    Some(quote! {
        #query_name => <#inner_type as ::dnf::DnfEvaluable>::validate_field_path(tail),
    })
}

/// Returns the element type of `Vec<T>` / `Option<Vec<T>>`, if applicable.
fn vec_element_type(type_str: &str) -> Option<String> {
    if let Some(inner) = type_str
        .strip_prefix("Vec<")
        .and_then(|s| s.strip_suffix(">"))
    {
        return Some(inner.to_string());
    }
    if let Some(inner) = type_str
        .strip_prefix("Option<Vec<")
        .and_then(|s| s.strip_suffix(">>"))
    {
        return Some(inner.to_string());
    }
    None
}

/// Returns the inner `HashMap<..>` / `BTreeMap<..>` string for a map or
/// `Option<Map>`, if applicable.
fn map_inner_type_str(type_str: &str) -> Option<&str> {
    if is_map_type(type_str) {
        return Some(type_str);
    }
    if type_str.starts_with("Option<HashMap<") || type_str.starts_with("Option<BTreeMap<") {
        return type_str
            .strip_prefix("Option<")
            .and_then(|s| s.strip_suffix(">"));
    }
    None
}

/// Returns the `rename` attribute value, if present.
fn get_rename_attribute(field: &Field) -> Option<String> {
    let mut rename_value = None;
    for_each_dnf_meta(field, |meta| {
        if meta.path.is_ident("rename") {
            if let Ok(value) = meta.value() {
                if let Ok(lit_str) = value.parse::<syn::LitStr>() {
                    rename_value = Some(lit_str.value());
                }
            }
        }
    });
    rename_value
}

/// Returns the `iter` attribute value, if present.
///
/// - `Some(None)` for `#[dnf(iter)]` (uses `.iter()`).
/// - `Some(Some("method"))` for `#[dnf(iter = "method")]` (uses a custom method).
/// - `None` if absent.
fn get_iter_attribute(field: &Field) -> Option<Option<String>> {
    let mut has_iter = false;
    let mut iter_method = None;
    for_each_dnf_meta(field, |meta| {
        if meta.path.is_ident("iter") {
            has_iter = true;
            if let Ok(value) = meta.value() {
                if let Ok(lit_str) = value.parse::<syn::LitStr>() {
                    iter_method = Some(lit_str.value());
                }
            }
        }
    });
    if has_iter {
        Some(iter_method)
    } else {
        None
    }
}

/// Generates value conversion code based on field type.
///
/// All types use `DnfField::evaluate()`; `#[dnf(iter)]` fields use a custom iterator method.
fn generate_value_conversion(
    field: &Field,
    field_name: &syn::Ident,
    _field_type: &syn::Type,
) -> syn::Result<proc_macro2::TokenStream> {
    // #[dnf(iter)]: use `any` over the custom collection.
    if let Some(iter_method) = get_iter_attribute(field) {
        let method = iter_method.unwrap_or_else(|| "iter".to_string());
        let method_ident: syn::Ident = syn::parse_str(&method).map_err(|err| {
            syn::Error::new_spanned(
                field,
                format!("invalid `iter` method name `{method}`: {err}"),
            )
        })?;
        return Ok(quote! {
            operator.any(self.#field_name.#method_ident(), value)
        });
    }

    Ok(quote! {
        ::dnf::DnfField::evaluate(&self.#field_name, operator, value)
    })
}

/// Returns `true` if a type is a built-in primitive that implements `DnfField`.
///
/// Covers types usable directly in queries without nested access:
/// - Primitives: `i8`–`i64`, `u8`–`u64`, `f32`, `f64`, `bool`, `String`, `Box<str>`, `Cow<str>`.
/// - Collections of primitives: `Vec<T>`, `HashSet<T>`, `HashMap<String, V>`.
fn is_primitive_or_builtin(type_str: &str) -> bool {
    if PRIMITIVES.contains(&type_str) {
        return true;
    }
    if type_str.starts_with("&") && type_str.contains("str") {
        return true;
    }
    if type_str.starts_with("Cow<") && type_str.contains("str") {
        return true;
    }
    if type_str == "Box<str>" {
        return true;
    }
    if let Some(inner) = type_str
        .strip_prefix("Vec<")
        .and_then(|s| s.strip_suffix(">"))
    {
        return is_primitive_or_builtin(inner);
    }
    if let Some(inner) = type_str
        .strip_prefix("HashSet<")
        .and_then(|s| s.strip_suffix(">"))
    {
        if inner == "f32" || inner == "f64" {
            return false;
        }
        return is_primitive_or_builtin(inner);
    }
    if is_map_type(type_str) {
        if let Some((key_type, value_type)) = extract_map_types(type_str) {
            return is_string_key(&key_type) && is_primitive_or_builtin(&value_type);
        }
    }
    false
}

/// Generates a `FieldInfo` for a field.
fn generate_field_info(field: &Field) -> Option<proc_macro2::TokenStream> {
    let field_name = field.ident.as_ref()?;
    let field_type = &field.ty;

    if has_skip_attribute(field) {
        return None;
    }

    let query_name = get_rename_attribute(field).unwrap_or_else(|| field_name.to_string());

    let type_str = quote!(#field_type).to_string();
    let type_str_normalized = type_str.replace(" ", "");

    // Look through Option<T> so Option<Vec>/Option<Map> report the collection kind, not Scalar.
    let kind_type = type_str_normalized
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
        .unwrap_or(&type_str_normalized);
    let field_kind = if get_iter_attribute(field).is_some() {
        quote! { ::dnf::FieldKind::Iter }
    } else if is_map_type(kind_type) {
        quote! { ::dnf::FieldKind::Map }
    } else if kind_type.starts_with("Vec<")
        || kind_type.starts_with("HashSet<")
        || kind_type.starts_with("BTreeSet<")
    {
        quote! { ::dnf::FieldKind::Iter }
    } else {
        quote! { ::dnf::FieldKind::Scalar }
    };

    Some(quote! {
        ::dnf::FieldInfo::with_kind(#query_name, #type_str_normalized, #field_kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_value_convertible_collections_reuse_scalar_leafs() {
        // (type, expected, description)
        let cases = [
            ("String", true, "scalar string"),
            ("&str", true, "string reference"),
            ("&'static str", true, "string reference with lifetime"),
            ("Cow<'static, str>", true, "cow string"),
            ("Box<str>", true, "boxed string"),
            ("Vec<&str>", true, "vec of string references"),
            ("Vec<Cow<'static, str>>", true, "vec of cow strings"),
            ("Vec<Box<str>>", true, "vec of boxed strings"),
            ("Vec<String>", true, "vec of strings"),
            (
                "Option<Vec<Cow<'static, str>>>",
                true,
                "optional vec of cows",
            ),
            ("HashSet<&str>", true, "set of string references"),
            ("HashSet<Cow<'static, str>>", true, "set of cow strings"),
            ("HashSet<f64>", false, "floats are not hashable"),
            (
                "Vec<HashMap<String, i64>>",
                false,
                "nested map is not a leaf",
            ),
            ("&String", false, "reference to String has no From<&T>"),
        ];

        for (type_str, expected, desc) in cases {
            assert_eq!(
                is_value_convertible(type_str),
                expected,
                "Failed: {} ({})",
                desc,
                type_str
            );
        }
    }

    #[test]
    fn test_all_field_types_use_dnf_field() {
        // Every supported field-type category should expand to a
        // `DnfField::evaluate(...)` call: primitives, collections, and
        // user-defined scalar types alike.
        let types = [
            // primitives
            "String",
            "u32",
            "i64",
            "f64",
            "bool",
            // collections
            "Vec<String>",
            "HashSet<i32>",
            // user-defined scalar types
            "Score",
            "CustomEnum",
            "MyStruct",
        ];

        for type_str in types {
            let input_str = format!("struct User {{ field: {} }}", type_str);
            let input: proc_macro2::TokenStream = input_str.parse().unwrap();

            let parsed: DeriveInput = syn::parse2(input).unwrap();
            let fields = match &parsed.data {
                Data::Struct(data) => match &data.fields {
                    Fields::Named(fields) => &fields.named,
                    _ => continue,
                },
                _ => continue,
            };

            if let Some(field) = fields.first() {
                let conversion =
                    generate_value_conversion(field, field.ident.as_ref().unwrap(), &field.ty)
                        .unwrap();
                let conversion_str = conversion.to_string();

                assert!(
                    conversion_str.contains("DnfField :: evaluate"),
                    "Type {} should use DnfField::evaluate(), got: {}",
                    type_str,
                    conversion_str
                );
            }
        }
    }

    #[test]
    fn test_iter_attribute_generates_any() {
        // Test that #[dnf(iter)] generates any call
        let input_str = "struct User { #[dnf(iter)] field: LinkedList<String> }";
        let input: proc_macro2::TokenStream = input_str.parse().unwrap();

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let fields = match &parsed.data {
            Data::Struct(data) => match &data.fields {
                Fields::Named(fields) => &fields.named,
                _ => panic!("Expected named fields"),
            },
            _ => panic!("Expected struct"),
        };

        let field = fields.first().unwrap();
        let conversion =
            generate_value_conversion(field, field.ident.as_ref().unwrap(), &field.ty).unwrap();
        let conversion_str = conversion.to_string();

        // Should use any with .iter()
        assert!(
            conversion_str.contains("any") && conversion_str.contains(". iter ()"),
            "Expected any with .iter(), got: {}",
            conversion_str
        );
    }

    #[test]
    fn test_iter_attribute_with_custom_method() {
        // Test that #[dnf(iter = "items")] generates any with custom method
        let input_str = "struct User { #[dnf(iter = \"items\")] field: CustomList<i32> }";
        let input: proc_macro2::TokenStream = input_str.parse().unwrap();

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let fields = match &parsed.data {
            Data::Struct(data) => match &data.fields {
                Fields::Named(fields) => &fields.named,
                _ => panic!("Expected named fields"),
            },
            _ => panic!("Expected struct"),
        };

        let field = fields.first().unwrap();
        let conversion =
            generate_value_conversion(field, field.ident.as_ref().unwrap(), &field.ty).unwrap();
        let conversion_str = conversion.to_string();

        // Should use any with .items()
        assert!(
            conversion_str.contains("any") && conversion_str.contains(". items ()"),
            "Expected any with .items(), got: {}",
            conversion_str
        );
    }

    #[test]
    fn test_invalid_iter_method_is_rejected() {
        let input_str = "struct User { #[dnf(iter = \"not valid!\")] field: LinkedList<String> }";
        let input: proc_macro2::TokenStream = input_str.parse().unwrap();

        let parsed: DeriveInput = syn::parse2(input).unwrap();
        let fields = match &parsed.data {
            Data::Struct(data) => match &data.fields {
                Fields::Named(fields) => &fields.named,
                _ => panic!("Expected named fields"),
            },
            _ => panic!("Expected struct"),
        };

        let field = fields.first().unwrap();
        let err = generate_field_match_arm(field)
            .expect_err("a malformed `iter` method name must not panic");
        assert!(
            err.to_string().contains("invalid `iter` method name"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_field_kind_looks_through_option() {
        // `Option<Vec<..>>` / `Option<HashMap<..>>` must keep their collection
        // kind so the parser and `validate` accept collection/map syntax.
        let cases = [
            ("Option<Vec<String>>", "FieldKind :: Iter"),
            ("Option<HashMap<String, u32>>", "FieldKind :: Map"),
            ("Option<BTreeMap<String, u32>>", "FieldKind :: Map"),
            ("Option<String>", "FieldKind :: Scalar"),
            ("Vec<String>", "FieldKind :: Iter"),
            ("HashMap<String, u32>", "FieldKind :: Map"),
        ];

        for (type_str, expected) in cases {
            let input_str = format!("struct User {{ field: {} }}", type_str);
            let input: proc_macro2::TokenStream = input_str.parse().unwrap();
            let parsed: DeriveInput = syn::parse2(input).unwrap();
            let fields = match &parsed.data {
                Data::Struct(data) => match &data.fields {
                    Fields::Named(fields) => &fields.named,
                    _ => panic!("Expected named fields"),
                },
                _ => panic!("Expected struct"),
            };

            let field = fields.first().unwrap();
            let info = generate_field_info(field).unwrap().to_string();
            assert!(
                info.contains(expected),
                "{} should be {}, got: {}",
                type_str,
                expected,
                info
            );
        }
    }
}
