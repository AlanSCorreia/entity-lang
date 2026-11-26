//! EBL lexer.

use crate::error::Diagnostic;
use crate::span::{SourceMap, Span};

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Ident(String),
    Number { value: f32, unit: Option<String> },
    String(String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Colon,
    Semicolon,
    Comma,
    Dot,
    Arrow,
    DoubleColon,
    Question,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    AndAnd,
    OrOr,
    Eof,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn lex(source: &str) -> Result<Vec<Token>, Diagnostic> {
    let map = SourceMap::new(source);
    let mut tokens = Vec::new();
    let mut position = 0usize;

    while position < source.len() {
        let rest = &source[position..];
        let Some(character) = rest.chars().next() else {
            break;
        };
        if character.is_whitespace() {
            position += character.len_utf8();
            continue;
        }
        if rest.starts_with("//") {
            position += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if let Some(stripped) = rest.strip_prefix("/*") {
            let Some(end) = stripped.find("*/") else {
                return Err(Diagnostic::syntax(
                    map.span(position, source.len()),
                    "comentário de bloco sem fechamento",
                ));
            };
            position += 2 + end + 2;
            continue;
        }

        let start = position;
        let kind = match character {
            '{' => {
                position += 1;
                TokenKind::LBrace
            }
            '}' => {
                position += 1;
                TokenKind::RBrace
            }
            '(' => {
                position += 1;
                TokenKind::LParen
            }
            ')' => {
                position += 1;
                TokenKind::RParen
            }
            '[' => {
                position += 1;
                TokenKind::LBracket
            }
            ']' => {
                position += 1;
                TokenKind::RBracket
            }
            ':' if rest.starts_with("::") => {
                position += 2;
                TokenKind::DoubleColon
            }
            ':' => {
                position += 1;
                TokenKind::Colon
            }
            ';' => {
                position += 1;
                TokenKind::Semicolon
            }
            ',' => {
                position += 1;
                TokenKind::Comma
            }
            '.' => {
                position += 1;
                TokenKind::Dot
            }
            '?' => {
                position += 1;
                TokenKind::Question
            }
            '+' => {
                position += 1;
                TokenKind::Plus
            }
            '-' if rest.starts_with("->") => {
                position += 2;
                TokenKind::Arrow
            }
            '-' => {
                position += 1;
                TokenKind::Minus
            }
            '*' => {
                position += 1;
                TokenKind::Star
            }
            '/' => {
                position += 1;
                TokenKind::Slash
            }
            '%' => {
                position += 1;
                TokenKind::Percent
            }
            '>' if rest.starts_with(">=") => {
                position += 2;
                TokenKind::Ge
            }
            '>' => {
                position += 1;
                TokenKind::Gt
            }
            '<' if rest.starts_with("<=") => {
                position += 2;
                TokenKind::Le
            }
            '<' => {
                position += 1;
                TokenKind::Lt
            }
            '=' if rest.starts_with("==") => {
                position += 2;
                TokenKind::EqEq
            }
            '=' => {
                position += 1;
                TokenKind::Eq
            }
            '!' if rest.starts_with("!=") => {
                position += 2;
                TokenKind::NotEq
            }
            '!' => {
                position += 1;
                TokenKind::Bang
            }
            '&' if rest.starts_with("&&") => {
                position += 2;
                TokenKind::AndAnd
            }
            '|' if rest.starts_with("||") => {
                position += 2;
                TokenKind::OrOr
            }
            '"' | '\'' => {
                let (value, consumed) = lex_string(rest).map_err(|message| {
                    Diagnostic::syntax(map.span(start, source.len()), message)
                })?;
                position += consumed;
                TokenKind::String(value)
            }
            '0'..='9' => {
                let (value, unit, consumed) = lex_number(rest)
                    .map_err(|message| Diagnostic::syntax(map.span(start, start + 1), message))?;
                position += consumed;
                TokenKind::Number { value, unit }
            }
            character if is_ident_start(character) => {
                let mut end = character.len_utf8();
                while let Some(next) = rest[end..].chars().next() {
                    if !is_ident_continue(next) {
                        break;
                    }
                    end += next.len_utf8();
                }
                let value = rest[..end].to_string();
                position += end;
                TokenKind::Ident(value)
            }
            other => {
                return Err(Diagnostic::syntax(
                    map.span(start, start + other.len_utf8()),
                    format!("caractere inesperado '{other}'"),
                ));
            }
        };
        tokens.push(Token {
            kind,
            span: map.span(start, position),
        });
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: map.span(source.len(), source.len()),
    });
    Ok(tokens)
}

fn is_ident_start(character: char) -> bool {
    character.is_alphabetic() || character == '_'
}

fn is_ident_continue(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn lex_string(rest: &str) -> Result<(String, usize), String> {
    let Some(quote) = rest.chars().next() else {
        return Err("string vazia".to_string());
    };
    let mut value = String::new();
    let mut escaped = false;
    for (index, character) in rest[quote.len_utf8()..].char_indices() {
        if escaped {
            value.push(match character {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            });
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == quote {
            return Ok((value, quote.len_utf8() + index + character.len_utf8()));
        } else {
            value.push(character);
        }
    }
    Err("string não terminada".to_string())
}

fn lex_number(rest: &str) -> Result<(f32, Option<String>, usize), String> {
    let mut seen_dot = false;
    let mut end = 0usize;
    for (index, character) in rest.char_indices() {
        match character {
            '0'..='9' => end = index + character.len_utf8(),
            '.' if !seen_dot => {
                seen_dot = true;
                end = index + character.len_utf8();
            }
            _ => break,
        }
    }
    if end == 0 {
        return Err("número inválido".to_string());
    }
    let value = rest[..end]
        .parse::<f32>()
        .map_err(|_| format!("número inválido: {}", &rest[..end]))?;

    // Unit immediately adjacent to the number: 1.0s, 120°, 25%.
    let mut unit_end = end;
    for character in rest[end..].chars() {
        if character.is_ascii_alphabetic() || matches!(character, '%' | '°' | '/') {
            unit_end += character.len_utf8();
        } else {
            break;
        }
    }
    if unit_end > end {
        return Ok((value, Some(rest[end..unit_end].to_string()), unit_end));
    }

    // Unit separated by whitespace: `20.0 blocks`, `1.15 blocks/s`.
    // Never cross a line break here: a number at the end of a field must not
    // consume the identifier of the next line as its unit.
    let mut cursor = end;
    let mut crossed_line = false;
    while let Some(character) = rest[cursor..].chars().next() {
        if !character.is_whitespace() {
            break;
        }
        if matches!(character, '\n' | '\r') {
            crossed_line = true;
        }
        cursor += character.len_utf8();
    }
    if cursor == end || crossed_line {
        return Ok((value, None, end));
    }
    let Some(character) = rest[cursor..].chars().next() else {
        return Ok((value, None, end));
    };
    if matches!(character, '%' | '°') {
        return Ok((
            value,
            Some(character.to_string()),
            cursor + character.len_utf8(),
        ));
    }
    if !is_ident_start(character) {
        return Ok((value, None, end));
    }
    let mut word_end = cursor + character.len_utf8();
    while let Some(next) = rest[word_end..].chars().next() {
        if !is_ident_continue(next) {
            break;
        }
        word_end += next.len_utf8();
    }
    let unit_word = &rest[cursor..word_end];
    if is_reserved_word(unit_word) {
        return Ok((value, None, end));
    }
    let mut unit = unit_word.to_string();
    let mut final_end = word_end;
    if rest[final_end..].starts_with('/') {
        if let Some(next) = rest[final_end + 1..].chars().next() {
            if is_ident_start(next) {
                let mut denominator_end = final_end + 1 + next.len_utf8();
                while let Some(next) = rest[denominator_end..].chars().next() {
                    if !is_ident_continue(next) {
                        break;
                    }
                    denominator_end += next.len_utf8();
                }
                unit.push('/');
                unit.push_str(&rest[final_end + 1..denominator_end]);
                final_end = denominator_end;
            }
        }
    }
    Ok((value, Some(unit), final_end))
}

fn is_reserved_word(word: &str) -> bool {
    matches!(
        word,
        "module"
            | "memory"
            | "sense"
            | "state"
            | "default"
            | "on"
            | "enter"
            | "exit"
            | "every"
            | "after"
            | "when"
            | "else"
            | "if"
            | "for"
            | "in"
            | "return"
            | "transaction"
            | "let"
            | "priority"
            | "phase"
            | "high"
            | "normal"
            | "low"
            | "pre"
            | "post"
            | "true"
            | "false"
            | "and"
            | "or"
            | "not"
            | "self"
            | "Option"
    )
}
