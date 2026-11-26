//! Autocomplete for `NAMESPACE::value` symbols.

use crate::catalog::SymbolCatalog;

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

fn floor_char_boundary(source: &str, offset: usize) -> usize {
    let mut offset = offset.min(source.len());
    while offset > 0 && !source.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}
