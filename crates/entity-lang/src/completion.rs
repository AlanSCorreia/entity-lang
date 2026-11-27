//! Autocomplete for `NAMESPACE::value` symbols and schema-aware names.

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::SymbolCatalog;
use crate::esl::EslDomain;
use crate::format::Language;
use crate::schema::{FieldType, SchemaCatalog};

/// A completion candidate for a symbol value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    /// Suggested value (the text after `NAMESPACE::`).
    pub label: String,
    /// Namespace of the symbol.
    pub namespace: String,
    /// Byte offset where the replacement starts.
    pub replace_start: usize,
    /// Byte offset where the replacement ends (exclusive).
    pub replace_end: usize,
}

/// Cursor context inside a `NAMESPACE::value` symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SymbolContext {
    /// Namespace before `::`.
    pub namespace: String,
    /// Identifier fragment before the cursor.
    pub prefix: String,
    /// Byte offset where the value starts.
    pub replace_start: usize,
    /// Byte offset after the current value fragment.
    pub replace_end: usize,
}

/// Finds a `NAMESPACE::value` context around a byte offset.
///
/// The cursor must be inside the value part (after `::`). The offset is clamped
/// to the source length and rounded down to a UTF-8 boundary.
pub fn symbol_context(source: &str, offset: usize) -> Option<SymbolContext> {
    let offset = floor_char_boundary(source, offset);
    let mut value_start = offset;
    while let Some((index, character)) = source[..value_start].char_indices().next_back() {
        if is_ident_char(character) {
            value_start = index;
        } else {
            break;
        }
    }

    if !source[..value_start].ends_with("::") {
        return None;
    }
    let namespace_end = value_start - 2;
    let mut namespace_start = namespace_end;
    while let Some((index, character)) = source[..namespace_start].char_indices().next_back() {
        if is_ident_char(character) {
            namespace_start = index;
        } else {
            break;
        }
    }
    if namespace_start == namespace_end {
        return None;
    }

    let prefix = source[value_start..offset].to_string();
    let mut replace_end = offset;
    while let Some(character) = source[replace_end..].chars().next() {
        if is_ident_char(character) {
            replace_end += character.len_utf8();
        } else {
            break;
        }
    }

    Some(SymbolContext {
        namespace: source[namespace_start..namespace_end].to_string(),
        prefix,
        replace_start: value_start,
        replace_end,
    })
}

/// Returns matching values for the `NAMESPACE::value` context at `offset`.
///
/// Only namespaces registered with a closed value set produce candidates.
/// Completions are sorted by value (the catalog uses a `BTreeSet`).
pub fn completions(source: &str, offset: usize, catalog: &SymbolCatalog) -> Vec<Completion> {
    let Some(context) = symbol_context(source, offset) else {
        return Vec::new();
    };
    let Some(values) = catalog.values(&context.namespace) else {
        return Vec::new();
    };

    values
        .filter(|value| value.starts_with(&context.prefix))
        .map(|value| Completion {
            label: value.to_string(),
            namespace: context.namespace.clone(),
            replace_start: context.replace_start,
            replace_end: context.replace_end,
        })
        .collect()
}

fn is_ident_char(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// A schema-aware completion candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaCompletion {
    /// Suggested component name (EDL) or property name (ESL).
    pub label: String,
    /// Component that declares the candidate, when it comes from a schema field.
    ///
    /// `None` for component-name candidates, custom properties and symbol
    /// completions. When several components share a field name, this is the
    /// first component in sorted order.
    pub component: Option<String>,
    /// Byte offset where the replacement starts.
    pub replace_start: usize,
    /// Byte offset where the replacement ends (exclusive).
    pub replace_end: usize,
}

/// Returns schema-aware completions for the context at `offset`.
///
/// - In EDL, completes the `name` attribute of a `<component>` element with
///   component names from the schema.
/// - In ESL, completes declaration properties inside a rule body. In `stats`
///   only numeric fields are offered; `visual` offers any field type.
/// - EBL and unsupported contexts return no candidates.
///
/// Candidates are sorted and deduplicated, so shared field names appear once.
pub fn schema_completions(
    source: &str,
    offset: usize,
    schema: &SchemaCatalog,
    language: Language,
) -> Vec<SchemaCompletion> {
    let offset = floor_char_boundary(source, offset);
    match language {
        Language::Edl => edl_schema_completions(source, offset, schema),
        Language::Esl => esl_completions(source, offset, Some(schema)),
        Language::Ebl => Vec::new(),
    }
}

/// Returns ESL completions for the context at `offset`.
///
/// Besides schema properties and enum values, this understands the v2 syntax:
/// custom property names inside `var(--...)` and the `strict` value of
/// `@cascade`. `schema` is optional, so `var()` completions work without an EDL
/// schema.
pub fn esl_completions(
    source: &str,
    offset: usize,
    schema: Option<&SchemaCatalog>,
) -> Vec<SchemaCompletion> {
    let offset = floor_char_boundary(source, offset);

    if let Some(items) = esl_cascade_completion(source, offset) {
        return items;
    }
    if let Some(items) = esl_var_completion(source, offset) {
        return items;
    }
    if let Some(schema) = schema {
        if let Some(items) = esl_enum_value_completion(source, offset, schema) {
            return items;
        }
        return esl_schema_completions(source, offset, schema);
    }
    Vec::new()
}

fn edl_schema_completions(
    source: &str,
    offset: usize,
    schema: &SchemaCatalog,
) -> Vec<SchemaCompletion> {
    let Some(tag_start) = enclosing_tag_start(source, offset) else {
        return Vec::new();
    };
    if !source[tag_start..].starts_with("<component") {
        return Vec::new();
    }
    let after_name = &source[tag_start + "<component".len()..];
    if !after_name
        .starts_with(|character: char| character.is_whitespace() || matches!(character, '>' | '/'))
    {
        return Vec::new();
    }
    if !inside_edl_body(source, tag_start) {
        return Vec::new();
    }
    let Some((value_start, value_end)) = attribute_value_range(source, tag_start, "name") else {
        return Vec::new();
    };
    if offset < value_start || offset > value_end {
        return Vec::new();
    }

    let prefix = &source[value_start..offset];
    schema
        .components()
        .filter(|component| component.name.starts_with(prefix))
        .map(|component| SchemaCompletion {
            label: component.name.clone(),
            component: None,
            replace_start: value_start,
            replace_end: value_end,
        })
        .collect()
}

fn esl_schema_completions(
    source: &str,
    offset: usize,
    schema: &SchemaCatalog,
) -> Vec<SchemaCompletion> {
    let Some((start, end, prefix, domain)) = esl_property_context(source, offset) else {
        return Vec::new();
    };

    let mut labels = BTreeMap::new();
    for component in schema.components() {
        for (name, field) in &component.fields {
            if name.starts_with(&prefix) && domain_allows(domain, field.ty) {
                labels
                    .entry(name.clone())
                    .or_insert_with(|| component.name.clone());
            }
        }
    }
    labels
        .into_iter()
        .map(|(label, component)| SchemaCompletion {
            label,
            component: Some(component),
            replace_start: start,
            replace_end: end,
        })
        .collect()
}

fn domain_allows(domain: Option<EslDomain>, ty: FieldType) -> bool {
    match domain {
        Some(EslDomain::Stats) => matches!(ty, FieldType::Integer | FieldType::Float),
        Some(EslDomain::Visual) | None => true,
    }
}

fn esl_cascade_completion(source: &str, offset: usize) -> Option<Vec<SchemaCompletion>> {
    let state = scan_esl(source, offset);
    if state.in_comment || state.quote.is_some() || state.depth != 0 {
        return None;
    }
    let revision = source[..offset].rfind("@cascade")?;
    let state_at_revision = scan_esl(source, revision);
    if state_at_revision.in_comment || state_at_revision.quote.is_some() {
        return None;
    }
    if revision > 0 {
        let previous = source[..revision].chars().next_back()?;
        if !previous.is_whitespace() && !matches!(previous, ';' | '}') {
            return None;
        }
    }
    if source[..revision].contains('{') {
        return None;
    }
    let rest = &source[revision + "@cascade".len()..offset];
    if rest.contains(';') {
        return None;
    }
    let mut start = revision + "@cascade".len();
    while start < offset
        && source[start..offset]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        start += source[start..].chars().next()?.len_utf8();
    }
    let prefix = &source[start..offset];
    if prefix.chars().any(char::is_whitespace) {
        return None;
    }
    let end = value_end(source, offset);
    Some(completion_items(
        ["strict", "default"]
            .into_iter()
            .filter(|value| value.starts_with(prefix))
            .map(str::to_string)
            .collect(),
        start,
        end,
    ))
}

fn esl_var_completion(source: &str, offset: usize) -> Option<Vec<SchemaCompletion>> {
    let state = scan_esl(source, offset);
    if state.in_comment || state.quote.is_some() {
        return None;
    }
    let call = source[..offset].rfind("var(")?;
    let state_at_call = scan_esl(source, call);
    if state_at_call.in_comment || state_at_call.quote.is_some() {
        return None;
    }
    if call > 0 {
        let previous = source[..call].chars().next_back()?;
        if is_ident_char(previous) {
            return None;
        }
    }
    let argument = &source[call + "var(".len()..offset];
    if argument.contains(')') || argument.contains(',') {
        return None;
    }
    let mut start = call + "var(".len();
    while start < offset
        && source[start..offset]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        start += source[start..].chars().next()?.len_utf8();
    }
    let prefix = &source[start..offset];
    if !(prefix.is_empty() || prefix == "-" || prefix.starts_with("--")) {
        return None;
    }
    let end = value_end(source, offset);
    Some(completion_items(
        custom_property_names(source)
            .into_iter()
            .filter(|name| name.starts_with(prefix))
            .collect(),
        start,
        end,
    ))
}

fn esl_enum_value_completion(
    source: &str,
    offset: usize,
    schema: &SchemaCatalog,
) -> Option<Vec<SchemaCompletion>> {
    let (start, end, prefix, property, domain) = esl_value_context(source, offset)?;
    let mut labels = BTreeMap::new();
    for component in schema.components() {
        let Some(field) = component.field(&property) else {
            continue;
        };
        if field.ty != FieldType::Enum || !domain_allows(domain, field.ty) {
            continue;
        }
        for value in &field.values {
            if value.starts_with(&prefix) {
                labels
                    .entry(value.clone())
                    .or_insert_with(|| component.name.clone());
            }
        }
    }
    Some(
        labels
            .into_iter()
            .map(|(label, component)| SchemaCompletion {
                label,
                component: Some(component),
                replace_start: start,
                replace_end: end,
            })
            .collect(),
    )
}

fn custom_property_names(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut index = 0usize;
    let mut in_comment = false;
    let mut quote = None;
    let mut escaped = false;

    while index < source.len() {
        let rest = &source[index..];
        let Some(character) = rest.chars().next() else {
            break;
        };
        if in_comment {
            if rest.starts_with("*/") {
                in_comment = false;
                index += 2;
            } else {
                index += character.len_utf8();
            }
            continue;
        }
        if let Some(current) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == current {
                quote = None;
            }
            index += character.len_utf8();
            continue;
        }
        if rest.starts_with("/*") {
            in_comment = true;
            index += 2;
            continue;
        }
        if matches!(character, '"' | '\'') {
            quote = Some(character);
            index += character.len_utf8();
            continue;
        }
        if rest.starts_with("--") {
            if index > 0 {
                let previous = source[..index].chars().next_back();
                if previous.is_some_and(|character| is_property_char(character) || character == '-')
                {
                    index += 1;
                    continue;
                }
            }
            let mut end = index + 2;
            while let Some(character) = source[end..].chars().next() {
                if is_property_char(character) || character == '-' {
                    end += character.len_utf8();
                } else {
                    break;
                }
            }
            if end > index + 2 && source[end..].trim_start().starts_with(':') {
                names.insert(source[index..end].to_string());
                index = end;
                continue;
            }
        }
        index += character.len_utf8();
    }
    names
}

fn value_end(source: &str, offset: usize) -> usize {
    let mut end = offset;
    while let Some(character) = source[end..].chars().next() {
        if is_property_char(character) || character == '-' {
            end += character.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn completion_items(
    labels: BTreeSet<String>,
    replace_start: usize,
    replace_end: usize,
) -> Vec<SchemaCompletion> {
    labels
        .into_iter()
        .map(|label| SchemaCompletion {
            label,
            component: None,
            replace_start,
            replace_end,
        })
        .collect()
}

fn esl_value_context(
    source: &str,
    offset: usize,
) -> Option<(usize, usize, String, String, Option<EslDomain>)> {
    let state = scan_esl(source, offset);
    if state.in_comment || state.depth == 0 {
        return None;
    }
    let boundary = source[..offset]
        .rfind([';', '{', '}'])
        .map_or(0, |index| index + 1);
    let colon = boundary + source[boundary..offset].find(':')?;
    let property = source[boundary..colon].trim();
    if property.is_empty() || property.contains([':', '{', '}']) {
        return None;
    }
    let mut start = colon + 1;
    while start < offset
        && source[start..offset]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        start += source[start..].chars().next()?.len_utf8();
    }
    if start < offset && matches!(source[start..].chars().next(), Some('"') | Some('\'')) {
        start += source[start..].chars().next()?.len_utf8();
    }
    if start > offset || source[start..offset].contains([';', '{', '}']) {
        return None;
    }
    let prefix = source[start..offset].to_string();
    let end = value_end(source, offset);
    Some((start, end, prefix, property.to_string(), state.domain))
}

fn esl_property_context(
    source: &str,
    offset: usize,
) -> Option<(usize, usize, String, Option<EslDomain>)> {
    let mut start = offset;
    while let Some((index, character)) = source[..start].char_indices().next_back() {
        if is_property_char(character) {
            start = index;
        } else {
            break;
        }
    }
    let mut end = offset;
    while let Some(character) = source[end..].chars().next() {
        if is_property_char(character) {
            end += character.len_utf8();
        } else {
            break;
        }
    }

    let state = scan_esl(source, start);
    if state.in_comment || state.quote.is_some() || state.depth == 0 {
        return None;
    }
    if !matches!(
        source[..start].trim_end().chars().next_back(),
        Some('{') | Some(';')
    ) {
        return None;
    }

    Some((start, end, source[start..offset].to_string(), state.domain))
}

#[derive(Default)]
struct EslScan {
    depth: usize,
    domain: Option<EslDomain>,
    in_comment: bool,
    quote: Option<char>,
}

fn scan_esl(source: &str, end: usize) -> EslScan {
    let mut state = EslScan::default();
    let mut index = 0usize;
    while index < end {
        let rest = &source[index..end];
        let Some(character) = rest.chars().next() else {
            break;
        };
        if state.in_comment {
            if rest.starts_with("*/") {
                state.in_comment = false;
                index += 2;
            } else {
                index += character.len_utf8();
            }
            continue;
        }
        if let Some(quote) = state.quote {
            if character == quote {
                state.quote = None;
            }
            index += character.len_utf8();
            continue;
        }
        if rest.starts_with("/*") {
            state.in_comment = true;
            index += 2;
            continue;
        }
        match character {
            '"' | '\'' => state.quote = Some(character),
            '{' => state.depth += 1,
            '}' => state.depth = state.depth.saturating_sub(1),
            '@' => {
                if let Some(name) = rest.strip_prefix("@domain") {
                    if name.chars().next().is_some_and(char::is_whitespace) {
                        let trimmed = name.trim_start();
                        let name_end = trimmed
                            .find(|candidate: char| {
                                candidate.is_whitespace() || candidate == ';' || candidate == '{'
                            })
                            .unwrap_or(trimmed.len());
                        if let Some(domain) = EslDomain::parse(&trimmed[..name_end]) {
                            state.domain = Some(domain);
                        }
                    }
                }
            }
            _ => {}
        }
        index += character.len_utf8();
    }
    state
}

fn is_property_char(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '-')
}

fn enclosing_tag_start(source: &str, offset: usize) -> Option<usize> {
    let tag_start = source[..offset].rfind('<')?;
    if source[tag_start..offset].contains('>') {
        return None;
    }
    Some(tag_start)
}

fn inside_edl_body(source: &str, offset: usize) -> bool {
    let Some(body_start) = source[..offset].rfind("<body") else {
        return false;
    };
    !source[body_start..offset].contains("</body>")
}

fn attribute_value_range(
    source: &str,
    tag_start: usize,
    attribute: &str,
) -> Option<(usize, usize)> {
    let mut position = tag_start + 1;
    while let Some(character) = source[position..].chars().next() {
        if character.is_whitespace() || matches!(character, '/' | '>') {
            break;
        }
        position += character.len_utf8();
    }

    loop {
        while let Some(character) = source[position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            position += character.len_utf8();
        }
        if position >= source.len()
            || source[position..].starts_with('>')
            || source[position..].starts_with("/>")
        {
            return None;
        }

        let key_start = position;
        while let Some(character) = source[position..].chars().next() {
            if character.is_whitespace() || matches!(character, '=' | '>') {
                break;
            }
            position += character.len_utf8();
        }
        let key = &source[key_start..position];
        while let Some(character) = source[position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            position += character.len_utf8();
        }
        if !source[position..].starts_with('=') {
            // A bare or malformed attribute before the target should not
            // disable completion for the rest of the tag. Defensive guard: if
            // a future delimiter ever stops the key scan without consuming it,
            // advance one byte so the loop cannot spin.
            if position == key_start {
                position += source[position..].chars().next()?.len_utf8();
            }
            continue;
        }
        position += 1;
        while let Some(character) = source[position..].chars().next() {
            if !character.is_whitespace() {
                break;
            }
            position += character.len_utf8();
        }
        let quote = source[position..]
            .chars()
            .next()
            .filter(|character| matches!(character, '"' | '\''));
        let Some(quote) = quote else {
            // Completion only makes sense inside quotes: an unquoted target
            // value is not completed. Other unquoted values are skipped so the
            // attributes after them still complete.
            if key == attribute {
                return None;
            }
            while let Some(character) = source[position..].chars().next() {
                if character.is_whitespace() || matches!(character, '/' | '>') {
                    break;
                }
                position += character.len_utf8();
            }
            continue;
        };
        position += quote.len_utf8();
        let value_start = position;
        let value_end = position + source[position..].find(quote)?;
        if key == attribute {
            return Some((value_start, value_end));
        }
        position = value_end + quote.len_utf8();
    }
}

fn floor_char_boundary(source: &str, offset: usize) -> usize {
    let mut offset = offset.min(source.len());
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}
