//! EBL parser.
//!
//! The parser builds a full AST but does not execute behavior. Execution is the
//! responsibility of the host game or of the Bevy adapter.

use crate::error::Diagnostic;
use crate::span::Span;

use super::ast::*;
use super::lexer::{lex, Token, TokenKind};

pub fn parse_ebl(source: &str) -> Result<EblModule, Diagnostic> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        tokens,
        position: 0,
    };
    parser.parse_module()
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> &TokenKind {
        &self.tokens[self.position.min(self.tokens.len() - 1)].kind
    }

    fn peek_next(&self) -> &TokenKind {
        &self.tokens[(self.position + 1).min(self.tokens.len() - 1)].kind
    }

    fn span(&self) -> Span {
        self.tokens[self.position.min(self.tokens.len() - 1)].span
    }

    fn advance(&mut self) -> Token {
        let token = self.tokens[self.position.min(self.tokens.len() - 1)].clone();
        if self.position < self.tokens.len() - 1 {
            self.position += 1;
        }
        token
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::syntax(self.span(), message)
    }

    fn expect(&mut self, kind: TokenKind) -> Result<Token, Diagnostic> {
        if self.peek() == &kind {
            Ok(self.advance())
        } else {
            Err(self.error(format!("esperado {kind:?}, encontrado {:?}", self.peek())))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), Diagnostic> {
        let span = self.span();
        match self.advance().kind {
            TokenKind::Ident(value) => Ok((value, span)),
            other => Err(Diagnostic::syntax(
                span,
                format!("esperado identificador, encontrado {other:?}"),
            )),
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<Span, Diagnostic> {
        let span = self.span();
        if self.eat_word(word) {
            Ok(span)
        } else {
            Err(self.error(format!("esperado '{word}', encontrado {:?}", self.peek())))
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.peek_is_word(word) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn peek_is_word(&self, word: &str) -> bool {
        matches!(self.peek(), TokenKind::Ident(value) if value == word)
    }

    fn skip_semicolons(&mut self) {
        while matches!(self.peek(), TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn parse_module(&mut self) -> Result<EblModule, Diagnostic> {
        let start = self.span();
        self.expect_word("module")?;
        let (id, _) = self.expect_ident()?;
        if id.is_empty() {
            return Err(self.error("module sem id"));
        }
        self.expect(TokenKind::LBrace)?;
        let mut version = None;
        let mut memories = Vec::new();
        let mut senses = Vec::new();
        let mut states = Vec::new();
        let mut handlers = Vec::new();
        let mut timers = Vec::new();
        loop {
            self.skip_semicolons();
            if matches!(self.peek(), TokenKind::RBrace) {
                let end = self.advance().span;
                return Ok(EblModule {
                    version: version.unwrap_or(crate::version::SCHEMA_VERSION),
                    id,
                    memories,
                    senses,
                    states,
                    handlers,
                    timers,
                    span: Span::new(start.start, end.end, start.line, start.column),
                });
            }
            if matches!(self.peek(), TokenKind::Eof) {
                return Err(self.error("module sem '}'"));
            }
            if self.peek_is_word("version") {
                if version.is_some() {
                    return Err(self.error("version duplicada"));
                }
                if !memories.is_empty()
                    || !senses.is_empty()
                    || !states.is_empty()
                    || !handlers.is_empty()
                    || !timers.is_empty()
                {
                    return Err(self.error("version deve vir antes dos itens"));
                }
                self.advance();
                let span = self.span();
                let version_value = match self.advance().kind {
                    TokenKind::Number { value, unit: None } => value,
                    _ => return Err(Diagnostic::syntax(span, "version exige um número inteiro")),
                };
                let parsed = if version_value.fract() == 0.0 {
                    u32::try_from(version_value as i64).ok()
                } else {
                    None
                };
                let Some(parsed) = parsed else {
                    return Err(Diagnostic::syntax(
                        span,
                        crate::version::unsupported_version_message("EBL", version_value),
                    ));
                };
                if !crate::version::is_supported_schema_version(parsed) {
                    return Err(Diagnostic::syntax(
                        span,
                        crate::version::unsupported_version_message("EBL", parsed),
                    ));
                }
                version = Some(parsed);
                self.skip_semicolons();
                continue;
            }
            if self.peek_is_word("memory") {
                memories.push(self.parse_memory()?);
            } else if self.peek_is_word("sense") {
                senses.push(self.parse_sense()?);
            } else if self.peek_is_word("state") {
                states.push(self.parse_state()?);
            } else if self.peek_is_word("on") {
                handlers.push(self.parse_event_handler()?);
            } else if self.peek_is_word("every") || self.peek_is_word("after") {
                timers.push(self.parse_module_timer()?);
            } else {
                return Err(self.error(format!("item de módulo desconhecido: {:?}", self.peek())));
            }
        }
    }

    fn parse_memory(&mut self) -> Result<MemoryBlock, Diagnostic> {
        let start = self.expect_word("memory")?;
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        loop {
            self.skip_semicolons();
            if matches!(self.peek(), TokenKind::RBrace) {
                let end = self.advance().span;
                return Ok(MemoryBlock {
                    fields,
                    span: Span::new(start.start, end.end, start.line, start.column),
                });
            }
            let (name, span) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            let default = if matches!(self.peek(), TokenKind::Eq) {
                self.advance();
                Some(self.parse_expr(0)?)
            } else {
                None
            };
            fields.push(MemoryField {
                name,
                ty,
                default,
                span,
            });
        }
    }

    fn parse_sense(&mut self) -> Result<SenseDecl, Diagnostic> {
        let start = self.expect_word("sense")?;
        let (name, _) = self.expect_ident()?;
        self.expect(TokenKind::LParen)?;
        let params = self.parse_sense_params()?;
        let end = self.expect(TokenKind::RParen)?.span;
        self.skip_semicolons();
        Ok(SenseDecl {
            name,
            params,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_state(&mut self) -> Result<StateDecl, Diagnostic> {
        let start = self.expect_word("state")?;
        let (name, _) = self.expect_ident()?;
        let default = if matches!(self.peek(), TokenKind::LParen) {
            self.advance();
            self.expect_word("default")?;
            self.expect(TokenKind::RParen)?;
            true
        } else {
            false
        };
        self.expect(TokenKind::LBrace)?;
        let mut items = Vec::new();
        loop {
            self.skip_semicolons();
            if matches!(self.peek(), TokenKind::RBrace) {
                let end = self.advance().span;
                return Ok(StateDecl {
                    name,
                    default,
                    items,
                    span: Span::new(start.start, end.end, start.line, start.column),
                });
            }
            if self.peek_is_word("on") {
                self.advance();
                if self.eat_word("enter") {
                    let block = self.parse_block()?;
                    items.push(StateItem::OnEnter(block));
                } else if self.eat_word("exit") {
                    let block = self.parse_block()?;
                    items.push(StateItem::OnExit(block));
                } else {
                    return Err(self.error("esperado 'enter' ou 'exit' após 'on' em state"));
                }
            } else if self.peek_is_word("when") {
                items.push(self.parse_when_item()?);
            } else if self.peek_is_word("every") {
                items.push(self.parse_state_every()?);
            } else if self.peek_is_word("after") {
                items.push(self.parse_state_after()?);
            } else {
                return Err(self.error(format!("item de state desconhecido: {:?}", self.peek())));
            }
        }
    }

    fn parse_when_item(&mut self) -> Result<StateItem, Diagnostic> {
        let start = self.expect_word("when")?;
        let guard = self.parse_expr(0)?;
        let (target, body) = if matches!(self.peek(), TokenKind::Arrow) {
            self.advance();
            let (target, _) = self.expect_ident()?;
            (Some(target), None)
        } else if matches!(self.peek(), TokenKind::LBrace) {
            (None, Some(self.parse_block()?))
        } else {
            return Err(self.error("'when' precisa de '-> state' ou bloco"));
        };
        let mut end = self.span();
        let else_item = if self.peek_is_word("else")
            && matches!(self.peek_next(), TokenKind::Ident(word) if word == "when")
        {
            self.advance();
            let item = self.parse_when_item()?;
            end = self.span();
            Some(Box::new(item))
        } else {
            None
        };
        Ok(StateItem::When {
            guard,
            target,
            body,
            else_item,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_state_every(&mut self) -> Result<StateItem, Diagnostic> {
        let start = self.expect_word("every")?;
        let every = self.parse_duration()?;
        let guard = if self.eat_word("when") {
            Some(self.parse_expr(0)?)
        } else {
            None
        };
        let body = self.parse_block()?;
        let end = self.span();
        Ok(StateItem::Every {
            every,
            guard,
            body,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_state_after(&mut self) -> Result<StateItem, Diagnostic> {
        let start = self.expect_word("after")?;
        let after = self.parse_duration()?;
        let guard = if self.eat_word("when") {
            Some(self.parse_expr(0)?)
        } else {
            None
        };
        let (target, body) = if matches!(self.peek(), TokenKind::Arrow) {
            self.advance();
            let (target, _) = self.expect_ident()?;
            (Some(target), None)
        } else if matches!(self.peek(), TokenKind::LBrace) {
            (None, Some(self.parse_block()?))
        } else {
            return Err(self.error("'after' precisa de '-> state' ou bloco"));
        };
        let end = self.span();
        Ok(StateItem::After {
            after,
            guard,
            target,
            body,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_event_handler(&mut self) -> Result<EventHandler, Diagnostic> {
        let start = self.expect_word("on")?;
        let (event, _) = self.expect_ident()?;
        self.expect(TokenKind::LParen)?;
        let params = self.parse_params()?;
        self.expect(TokenKind::RParen)?;
        let guard = if self.eat_word("when") {
            Some(self.parse_expr(0)?)
        } else {
            None
        };
        let mut priority = None;
        let mut phase = None;
        loop {
            if self.peek_is_word("priority") {
                self.advance();
                self.expect(TokenKind::Colon)?;
                priority = Some(self.parse_priority()?);
            } else if self.peek_is_word("phase") {
                self.advance();
                self.expect(TokenKind::Colon)?;
                phase = Some(self.parse_phase()?);
            } else {
                break;
            }
        }
        let result = if matches!(self.peek(), TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        let body = self.parse_block()?;
        let end = self.span();
        Ok(EventHandler {
            event,
            params,
            guard,
            priority,
            phase,
            result,
            body,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_module_timer(&mut self) -> Result<TimerDecl, Diagnostic> {
        let start = self.span();
        if self.eat_word("every") {
            let every = self.parse_duration()?;
            let guard = if self.eat_word("when") {
                Some(self.parse_expr(0)?)
            } else {
                None
            };
            let body = self.parse_block()?;
            let end = self.span();
            return Ok(TimerDecl {
                every: Some(every),
                after: None,
                guard,
                target: None,
                body: Some(body),
                span: Span::new(start.start, end.end, start.line, start.column),
            });
        }
        self.expect_word("after")?;
        let after = self.parse_duration()?;
        let guard = if self.eat_word("when") {
            Some(self.parse_expr(0)?)
        } else {
            None
        };
        let (target, body) = if matches!(self.peek(), TokenKind::Arrow) {
            self.advance();
            let (target, _) = self.expect_ident()?;
            (Some(target), None)
        } else if matches!(self.peek(), TokenKind::LBrace) {
            (None, Some(self.parse_block()?))
        } else {
            return Err(self.error("'after' precisa de '-> state' ou bloco"));
        };
        let end = self.span();
        Ok(TimerDecl {
            every: None,
            after: Some(after),
            guard,
            target,
            body,
            span: Span::new(start.start, end.end, start.line, start.column),
        })
    }

    fn parse_sense_params(&mut self) -> Result<Vec<SenseParam>, Diagnostic> {
        let mut params = Vec::new();
        if matches!(self.peek(), TokenKind::RParen) {
            return Ok(params);
        }
        loop {
            let (name, _) = self.expect_ident()?;
            self.expect(TokenKind::Colon)?;
            let value = self.parse_expr(0)?;
            params.push(SenseParam { name, value });
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                continue;
            }
            return Ok(params);
        }
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, Diagnostic> {
        let mut params = Vec::new();
        if matches!(self.peek(), TokenKind::RParen) {
            return Ok(params);
        }
        loop {
            let (name, _) = self.expect_ident()?;
            let ty = if matches!(self.peek(), TokenKind::Colon) {
                self.advance();
                Some(self.parse_type()?)
            } else {
                None
            };
            params.push(Param { name, ty });
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                continue;
            }
            return Ok(params);
        }
    }

    fn parse_type(&mut self) -> Result<TypeRef, Diagnostic> {
        let (mut name, _) = self.expect_ident()?;
        if matches!(self.peek(), TokenKind::DoubleColon) {
            self.advance();
            let (symbol, _) = self.expect_ident()?;
            if symbol == "custom" && matches!(self.peek(), TokenKind::LParen) {
                self.advance();
                let value = match self.advance().kind {
                    TokenKind::String(value) => value,
                    _ => return Err(self.error("custom(...) esperado em tipo simbólico")),
                };
                self.expect(TokenKind::RParen)?;
                name = format!("{name}::custom(\"{value}\")");
            } else {
                name = format!("{name}::{symbol}");
            }
        }
        let mut ty = TypeRef {
            name,
            optional: false,
            args: Vec::new(),
        };
        if matches!(self.peek(), TokenKind::Lt) {
            self.advance();
            loop {
                ty.args.push(self.parse_type()?);
                if matches!(self.peek(), TokenKind::Comma) {
                    self.advance();
                    continue;
                }
                self.expect(TokenKind::Gt)?;
                break;
            }
        }
        if matches!(self.peek(), TokenKind::Question) {
            self.advance();
            ty.optional = true;
        }
        Ok(ty)
    }

    fn parse_priority(&mut self) -> Result<Priority, Diagnostic> {
        if self.eat_word("high") {
            return Ok(Priority::High);
        }
        if self.eat_word("normal") {
            return Ok(Priority::Normal);
        }
        if self.eat_word("low") {
            return Ok(Priority::Low);
        }
        match self.peek() {
            TokenKind::Number { value, unit: None } => {
                let value = *value;
                self.advance();
                Ok(Priority::Number(value as i32))
            }
            _ => Err(self.error("priority deve ser high, normal, low ou número")),
        }
    }

    fn parse_phase(&mut self) -> Result<Phase, Diagnostic> {
        if self.eat_word("pre") {
            Ok(Phase::Pre)
        } else if self.eat_word("post") {
            Ok(Phase::Post)
        } else {
            Err(self.error("phase deve ser pre ou post"))
        }
    }

    fn parse_duration(&mut self) -> Result<Duration, Diagnostic> {
        let span = self.span();
        let (value, unit) = match self.advance().kind {
            TokenKind::Number {
                value,
                unit: Some(unit),
            } => (value, unit),
            _ => {
                return Err(Diagnostic::syntax(
                    span,
                    "duração precisa de número com unidade (s, ms ou ticks)",
                ))
            }
        };
        let unit = match unit.as_str() {
            "s" => DurationUnit::Seconds,
            "ms" => DurationUnit::Milliseconds,
            "ticks" => DurationUnit::Ticks,
            other => {
                return Err(Diagnostic::syntax(
                    span,
                    format!("unidade de duração desconhecida: {other}"),
                ))
            }
        };
        Ok(Duration { value, unit })
    }

    fn parse_block(&mut self) -> Result<Block, Diagnostic> {
        let start = self.expect(TokenKind::LBrace)?.span;
        let mut statements = Vec::new();
        loop {
            self.skip_semicolons();
            if matches!(self.peek(), TokenKind::RBrace) {
                let end = self.advance().span;
                return Ok(Block {
                    statements,
                    span: Span::new(start.start, end.end, start.line, start.column),
                });
            }
            statements.push(self.parse_stmt()?);
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.span();
        if self.eat_word("let") {
            let (name, _) = self.expect_ident()?;
            self.expect(TokenKind::Eq)?;
            let value = self.parse_expr(0)?;
            let fallback = if self.eat_word("else") {
                Some(self.parse_block()?)
            } else {
                None
            };
            self.skip_semicolons();
            return Ok(Stmt::Let {
                name,
                value,
                fallback,
                span: start,
            });
        }
        if self.eat_word("return") {
            let value = if matches!(self.peek(), TokenKind::Semicolon | TokenKind::RBrace) {
                None
            } else {
                Some(self.parse_expr(0)?)
            };
            self.skip_semicolons();
            return Ok(Stmt::Return { value, span: start });
        }
        if self.eat_word("if") {
            let condition = self.parse_expr(0)?;
            let then_block = self.parse_block()?;
            let else_block = if self.eat_word("else") {
                if self.eat_word("if") {
                    let nested = self.parse_if_after_keyword(start)?;
                    Some(Block {
                        statements: vec![nested],
                        span: start,
                    })
                } else {
                    Some(self.parse_block()?)
                }
            } else {
                None
            };
            return Ok(Stmt::If {
                condition,
                then_block,
                else_block,
                span: start,
            });
        }
        if self.eat_word("for") {
            let (binding, _) = self.expect_ident()?;
            self.expect_word("in")?;
            let iterable = self.parse_expr(0)?;
            let body = self.parse_block()?;
            return Ok(Stmt::For {
                binding,
                iterable,
                body,
                span: start,
            });
        }
        if self.eat_word("transaction") {
            let guard = if self.eat_word("when") {
                Some(self.parse_expr(0)?)
            } else {
                None
            };
            let body = self.parse_block()?;
            let else_block = if self.eat_word("else") {
                Some(self.parse_block()?)
            } else {
                None
            };
            return Ok(Stmt::Transaction {
                guard,
                body,
                else_block,
                span: start,
            });
        }
        let target = self.parse_expr(0)?;
        if matches!(self.peek(), TokenKind::Eq) {
            self.advance();
            let value = self.parse_expr(0)?;
            self.skip_semicolons();
            return Ok(Stmt::Assign {
                target,
                value,
                span: start,
            });
        }
        self.skip_semicolons();
        Ok(Stmt::Expr {
            expr: target,
            span: start,
        })
    }

    fn parse_if_after_keyword(&mut self, start: Span) -> Result<Stmt, Diagnostic> {
        let condition = self.parse_expr(0)?;
        let then_block = self.parse_block()?;
        let else_block = if self.eat_word("else") {
            Some(self.parse_block()?)
        } else {
            None
        };
        Ok(Stmt::If {
            condition,
            then_block,
            else_block,
            span: start,
        })
    }

    fn parse_expr(&mut self, min_precedence: u8) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        while let Some((operator, precedence)) = self.peek_binary() {
            if precedence < min_precedence {
                break;
            }
            self.advance();
            let right = self.parse_expr(precedence + 1)?;
            left = Expr::Binary {
                op: operator,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn peek_binary(&self) -> Option<(BinaryOp, u8)> {
        let result = match self.peek() {
            TokenKind::Plus => (BinaryOp::Add, 5),
            TokenKind::Minus => (BinaryOp::Subtract, 5),
            TokenKind::Star => (BinaryOp::Multiply, 6),
            TokenKind::Slash => (BinaryOp::Divide, 6),
            TokenKind::Percent => (BinaryOp::Modulo, 6),
            TokenKind::EqEq => (BinaryOp::Equal, 3),
            TokenKind::NotEq => (BinaryOp::NotEqual, 3),
            TokenKind::Lt => (BinaryOp::Less, 4),
            TokenKind::Le => (BinaryOp::LessEqual, 4),
            TokenKind::Gt => (BinaryOp::Greater, 4),
            TokenKind::Ge => (BinaryOp::GreaterEqual, 4),
            TokenKind::AndAnd => (BinaryOp::And, 2),
            TokenKind::OrOr => (BinaryOp::Or, 1),
            TokenKind::Ident(word) if word == "and" => (BinaryOp::And, 2),
            TokenKind::Ident(word) if word == "or" => (BinaryOp::Or, 1),
            _ => return None,
        };
        Some(result)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        if self.eat_word("not") {
            let value = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                value: Box::new(value),
            });
        }
        if matches!(self.peek(), TokenKind::Bang) {
            self.advance();
            let value = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Not,
                value: Box::new(value),
            });
        }
        if matches!(self.peek(), TokenKind::Minus) {
            self.advance();
            let value = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnaryOp::Negate,
                value: Box::new(value),
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut value = self.parse_primary()?;
        loop {
            if matches!(self.peek(), TokenKind::Dot) {
                self.advance();
                let (member, _) = self.expect_ident()?;
                value = Expr::Member {
                    object: Box::new(value),
                    member,
                };
            } else if matches!(self.peek(), TokenKind::Question) {
                self.advance();
                value = Expr::Optional(Box::new(value));
            } else if matches!(self.peek(), TokenKind::LParen) {
                let args = self.parse_args()?;
                value = Expr::Call {
                    callee: Box::new(value),
                    args,
                };
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn parse_args(&mut self) -> Result<Vec<Arg>, Diagnostic> {
        self.expect(TokenKind::LParen)?;
        let mut args = Vec::new();
        if matches!(self.peek(), TokenKind::RParen) {
            self.advance();
            return Ok(args);
        }
        loop {
            let name = if matches!(self.peek(), TokenKind::Ident(_))
                && matches!(self.peek_next(), TokenKind::Colon)
            {
                let (name, _) = self.expect_ident()?;
                self.expect(TokenKind::Colon)?;
                Some(name)
            } else {
                None
            };
            let value = self.parse_expr(0)?;
            args.push(Arg { name, value });
            if matches!(self.peek(), TokenKind::Comma) {
                self.advance();
                continue;
            }
            self.expect(TokenKind::RParen)?;
            return Ok(args);
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.span();
        match self.advance().kind {
            TokenKind::Number { value, unit } => Ok(Expr::Number { value, unit }),
            TokenKind::String(value) => Ok(Expr::String(value)),
            TokenKind::Ident(value) if value == "true" => Ok(Expr::Bool(true)),
            TokenKind::Ident(value) if value == "false" => Ok(Expr::Bool(false)),
            TokenKind::Ident(namespace) => {
                if matches!(self.peek(), TokenKind::DoubleColon) {
                    self.advance();
                    let (name, _) = self.expect_ident()?;
                    let custom = if name == "custom" && matches!(self.peek(), TokenKind::LParen) {
                        self.advance();
                        let value = match self.advance().kind {
                            TokenKind::String(value) => value,
                            _ => return Err(self.error("custom(...) espera uma string")),
                        };
                        self.expect(TokenKind::RParen)?;
                        Some(value)
                    } else {
                        None
                    };
                    Ok(Expr::Symbol(SymbolRef {
                        namespace,
                        name,
                        custom,
                    }))
                } else {
                    Ok(Expr::Ident(namespace))
                }
            }
            TokenKind::LParen => {
                let value = self.parse_expr(0)?;
                self.expect(TokenKind::RParen)?;
                Ok(Expr::Group(Box::new(value)))
            }
            other => Err(Diagnostic::syntax(
                span,
                format!("expressão inválida: {other:?}"),
            )),
        }
    }
}
