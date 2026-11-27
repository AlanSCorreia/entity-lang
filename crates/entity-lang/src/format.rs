//! Layout formatters for EDL, ESL and EBL.
//!
//! The formatters are deliberately conservative: they normalize line endings,
//! trailing whitespace, indentation, blank lines and the final newline. They do
//! not reflow attributes, split statements or reorder declarations. Comments and
//! string contents are preserved; multi-line strings are emitted verbatim.

use std::path::Path;

use crate::error::Diagnostic;

const INDENT: &str = "    ";

/// Language of a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// Entity Definition Language.
    Edl,
    /// Entity Style Language.
    Esl,
    /// Entity Behavior Language.
    Ebl,
}

impl Language {
    /// Detects the language from a file extension (without the leading dot).
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str()
        {
            "edl" => Some(Self::Edl),
            "esl" => Some(Self::Esl),
            "ebl" => Some(Self::Ebl),
            _ => None,
        }
    }

    /// Detects the language from a path extension.
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        path.as_ref()
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(Self::from_extension)
    }

    /// Formats `source`, parsing before and after the layout pass.
    ///
    /// # Errors
    ///
    /// Returns a [`Diagnostic`] when the input or the formatted output is not
    /// valid for the selected language.
    pub fn format(self, source: &str) -> Result<String, Diagnostic> {
        match self {
            Self::Edl => format_edl(source),
            Self::Esl => format_esl(source),
            Self::Ebl => format_ebl(source),
        }
    }
}

/// Formats an EDL document.
///
/// Only syntax and document structure are checked: `extends` and `<include>`
/// are not resolved, and typed schema instances are not validated. The
/// `<schema>` block and duplicate ids are still checked, so files that depend
/// on a prefab from another file can be formatted in isolation. For the
/// complete pipeline, use [`crate::parse_edl_with_includes`]; [`crate::parse_edl`]
/// covers everything except `<include>` expansion.
///
/// # Errors
///
/// Returns a [`Diagnostic`] when the source or the formatted result is
/// syntactically or structurally invalid (including the `<schema>` block and
/// duplicate ids). Schema-instance validation is not run.
pub fn format_edl(source: &str) -> Result<String, Diagnostic> {
    crate::parse_edl_unresolved(source)?;
    let formatted = format_edl_layout(source);
    crate::parse_edl_unresolved(&formatted)?;
    Ok(formatted)
}

/// Formats an ESL stylesheet.
///
/// # Errors
///
/// Returns a [`Diagnostic`] when the source or the formatted result is invalid.
pub fn format_esl(source: &str) -> Result<String, Diagnostic> {
    crate::parse_esl(source)?;
    let formatted = format_braces(source, false);
    crate::parse_esl(&formatted)?;
    Ok(formatted)
}

/// Formats an EBL module.
///
/// # Errors
///
/// Returns a [`Diagnostic`] when the source or the formatted result is invalid.
pub fn format_ebl(source: &str) -> Result<String, Diagnostic> {
    crate::parse_ebl(source)?;
    let formatted = format_braces(source, true);
    crate::parse_ebl(&formatted)?;
    Ok(formatted)
}

/// Formats source for the given language.
///
/// # Errors
///
/// Returns a [`Diagnostic`] when the source or the formatted result is invalid.
pub fn format_source(language: Language, source: &str) -> Result<String, Diagnostic> {
    language.format(source)
}

fn lines_preserving(source: &str) -> Vec<(&str, &str)> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    while start < source.len() {
        let rest = &source[start..];
        if let Some(newline) = rest.find('\n') {
            let raw = &rest[..newline];
            let (content, ending) = match raw.strip_suffix('\r') {
                Some(content) => (content, "\r\n"),
                None => (raw, "\n"),
            };
            lines.push((content, ending));
            start += newline + 1;
        } else {
            lines.push((rest, ""));
            break;
        }
    }
    lines
}

fn push_line(output: &mut String, pending_blank: &mut bool, indent: usize, content: &str) {
    if content.is_empty() {
        *pending_blank = true;
        return;
    }
    if !output.is_empty() && *pending_blank {
        output.push('\n');
    }
    *pending_blank = false;
    for _ in 0..indent {
        output.push_str(INDENT);
    }
    output.push_str(content);
    output.push('\n');
}

fn push_verbatim(output: &mut String, pending_blank: &mut bool, line: &str, ending: &str) {
    if !output.is_empty() && *pending_blank {
        output.push('\n');
    }
    *pending_blank = false;
    output.push_str(line);
    if ending.is_empty() {
        output.push('\n');
    } else {
        output.push_str(ending);
    }
}

fn push_indented_verbatim(
    output: &mut String,
    pending_blank: &mut bool,
    indent: usize,
    content: &str,
    ending: &str,
) {
    if !output.is_empty() && *pending_blank {
        output.push('\n');
    }
    *pending_blank = false;
    for _ in 0..indent {
        output.push_str(INDENT);
    }
    output.push_str(content);
    if ending.is_empty() {
        output.push('\n');
    } else {
        output.push_str(ending);
    }
}

fn format_braces(source: &str, line_comments: bool) -> String {
    let lines = lines_preserving(source);
    let mut output = String::new();
    let mut pending_blank = false;
    let mut state = BraceState::default();

    for (line, ending) in lines {
        let mut probe = state.clone();
        probe.scan(line, line_comments);
        let starts_in_quote = state.quote.is_some();
        let ends_in_quote = probe.quote.is_some();

        if starts_in_quote || ends_in_quote {
            let output_ending = if starts_in_quote && !ends_in_quote {
                "\n"
            } else {
                ending
            };
            if starts_in_quote {
                push_verbatim(&mut output, &mut pending_blank, line, output_ending);
            } else {
                let content = line.trim_start();
                let leading_closes = if state.block_comment {
                    0
                } else {
                    content
                        .chars()
                        .take_while(|character| *character == '}')
                        .count()
                };
                let indent = state.depth.saturating_sub(leading_closes);
                push_indented_verbatim(
                    &mut output,
                    &mut pending_blank,
                    indent,
                    content,
                    output_ending,
                );
            }
            state = probe;
            continue;
        }

        let content = line.trim_end().trim();
        if content.is_empty() {
            pending_blank = !output.is_empty();
            state = probe;
            continue;
        }
        let leading_closes = if state.block_comment {
            0
        } else {
            content
                .chars()
                .take_while(|character| *character == '}')
                .count()
        };
        let indent = state.depth.saturating_sub(leading_closes);
        state = probe;
        push_line(&mut output, &mut pending_blank, indent, content);
    }

    output
}

#[derive(Default, Clone)]
struct BraceState {
    depth: usize,
    block_comment: bool,
    quote: Option<char>,
    escaped: bool,
}

impl BraceState {
    fn scan(&mut self, line: &str, line_comments: bool) {
        let mut characters = line.chars().peekable();
        while let Some(character) = characters.next() {
            if self.block_comment {
                if character == '*' && characters.peek() == Some(&'/') {
                    characters.next();
                    self.block_comment = false;
                }
                continue;
            }
            if let Some(quote) = self.quote {
                if self.escaped {
                    self.escaped = false;
                } else if character == '\\' {
                    self.escaped = true;
                } else if character == quote {
                    self.quote = None;
                }
                continue;
            }
            match character {
                '/' if line_comments && characters.peek() == Some(&'/') => break,
                '/' if characters.peek() == Some(&'*') => {
                    characters.next();
                    self.block_comment = true;
                }
                '"' | '\'' => self.quote = Some(character),
                '{' => self.depth += 1,
                '}' => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
        }
    }
}

fn format_edl_layout(source: &str) -> String {
    let lines = lines_preserving(source);
    let mut output = String::new();
    let mut pending_blank = false;
    let mut state = EdlState::default();

    for (line, ending) in lines {
        if state.in_comment {
            let content = line.trim_end().trim();
            push_line(&mut output, &mut pending_blank, state.depth, content);
            if content.contains("-->") {
                state.in_comment = false;
            }
            continue;
        }

        if state.in_tag {
            let starts_quote = state.tag_quote.is_some();
            let ends_quote = quote_after(line, state.tag_quote).is_some();
            let output_ending = if starts_quote && !ends_quote {
                "\n"
            } else {
                ending
            };
            if starts_quote {
                push_verbatim(&mut output, &mut pending_blank, line, output_ending);
                state.tag_buffer.push_str(line);
                state.tag_buffer.push('\n');
            } else if ends_quote {
                let content = line.trim_start();
                push_indented_verbatim(
                    &mut output,
                    &mut pending_blank,
                    state.depth + 1,
                    content,
                    output_ending,
                );
                state.tag_buffer.push_str(content);
                state.tag_buffer.push('\n');
            } else {
                let content = line.trim_end().trim();
                push_line(&mut output, &mut pending_blank, state.depth + 1, content);
                state.tag_buffer.push_str(content);
                state.tag_buffer.push('\n');
            }
            if let Some(end) = find_tag_end(&state.tag_buffer) {
                let tag = state.tag_buffer[..=end].to_string();
                process_tag(&tag, &mut state.depth);
                state.in_tag = false;
                state.tag_buffer.clear();
                state.tag_quote = None;
            } else {
                state.tag_quote = quote_after(&state.tag_buffer, None);
            }
            continue;
        }

        let content = line.trim_end().trim();
        if content.is_empty() {
            pending_blank = !output.is_empty();
            continue;
        }
        let ends_quote = quote_after(content, None).is_some();
        if ends_quote {
            let content = line.trim_start();
            let indent = if content.starts_with("</") {
                state.depth.saturating_sub(1)
            } else {
                state.depth
            };
            push_indented_verbatim(&mut output, &mut pending_blank, indent, content, ending);
            scan_edl_line(content, &mut state);
            continue;
        }
        let indent = if content.starts_with("</") {
            state.depth.saturating_sub(1)
        } else {
            state.depth
        };
        scan_edl_line(content, &mut state);
        push_line(&mut output, &mut pending_blank, indent, content);
    }

    output
}

#[derive(Default)]
struct EdlState {
    depth: usize,
    in_comment: bool,
    in_tag: bool,
    tag_buffer: String,
    tag_quote: Option<char>,
}

fn scan_edl_line(content: &str, state: &mut EdlState) {
    let mut index = 0usize;
    while index < content.len() {
        let rest = &content[index..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            if let Some(end) = comment.find("-->") {
                index += 4 + end + 3;
            } else {
                state.in_comment = true;
                break;
            }
            continue;
        }
        if rest.starts_with('<') {
            if let Some(end) = find_tag_end(rest) {
                process_tag(&rest[..=end], &mut state.depth);
                index += end + 1;
            } else {
                state.in_tag = true;
                state.tag_buffer.clear();
                state.tag_buffer.push_str(rest);
                state.tag_quote = quote_after(rest, None);
                break;
            }
            continue;
        }
        let Some(character) = rest.chars().next() else {
            break;
        };
        index += character.len_utf8();
    }
}

fn process_tag(tag: &str, depth: &mut usize) {
    let tag = tag.trim();
    if tag.starts_with("</") {
        *depth = depth.saturating_sub(1);
    } else if !tag.ends_with("/>") {
        *depth += 1;
    }
}

fn find_tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if let Some(current) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == current {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '>' => return Some(index),
            _ => {}
        }
    }
    None
}

fn quote_after(text: &str, initial: Option<char>) -> Option<char> {
    let mut quote = initial;
    let mut escaped = false;
    for character in text.chars() {
        if let Some(current) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == current {
                quote = None;
            }
        } else if matches!(character, '"' | '\'') {
            quote = Some(character);
        }
    }
    quote
}
