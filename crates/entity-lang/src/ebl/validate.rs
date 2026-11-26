//! EBL validation.

use std::collections::BTreeSet;

use crate::catalog::SymbolCatalog;
use crate::error::Diagnostic;

use super::ast::*;

pub fn validate_ebl(module: &EblModule, catalog: &SymbolCatalog) -> Result<(), Diagnostic> {
    let mut state_names = BTreeSet::new();
    let mut default_count = 0usize;
    for state in &module.states {
        if !state_names.insert(state.name.clone()) {
            return Err(Diagnostic::validation(
                state.span,
                format!("state duplicado: {}", state.name),
            ));
        }
        if state.default {
            default_count += 1;
        }
    }
    if !module.states.is_empty() && default_count != 1 {
        return Err(Diagnostic::validation(
            module.span,
            "módulo com states precisa de exatamente um state (default)",
        ));
    }

    let mut memory_names = BTreeSet::new();
    for memory in &module.memories {
        for field in &memory.fields {
            if !memory_names.insert(field.name.clone()) {
                return Err(Diagnostic::validation(
                    field.span,
                    format!("campo de memória duplicado: {}", field.name),
                ));
            }
            if let Some(default) = &field.default {
                validate_expr(default, catalog, field.span)?;
            }
        }
    }

    let mut sense_names = BTreeSet::new();
    for sense in &module.senses {
        if !sense_names.insert(sense.name.clone()) {
            return Err(Diagnostic::validation(
                sense.span,
                format!("sense duplicado: {}", sense.name),
            ));
        }
        for param in &sense.params {
            validate_expr(&param.value, catalog, sense.span)?;
        }
    }

    for state in &module.states {
        for item in &state.items {
            validate_state_item(item, &state_names, catalog)?;
        }
    }
    for timer in &module.timers {
        validate_timer(timer, &state_names, catalog)?;
    }
    for handler in &module.handlers {
        if let Some(guard) = &handler.guard {
            validate_expr(guard, catalog, handler.span)?;
        }
        validate_block(&handler.body, catalog)?;
    }
    Ok(())
}

fn validate_state_item(
    item: &StateItem,
    states: &BTreeSet<String>,
    catalog: &SymbolCatalog,
) -> Result<(), Diagnostic> {
    match item {
        StateItem::OnEnter(block) | StateItem::OnExit(block) => validate_block(block, catalog),
        StateItem::When {
            guard,
            target,
            body,
            else_item,
            span,
        } => {
            validate_expr(guard, catalog, *span)?;
            if let Some(target) = target {
                if !states.contains(target) {
                    return Err(Diagnostic::validation(
                        *span,
                        format!("transição para state inexistente: {target}"),
                    ));
                }
            }
            if let Some(body) = body {
                validate_block(body, catalog)?;
            }
            if let Some(else_item) = else_item {
                validate_state_item(else_item, states, catalog)?;
            }
            Ok(())
        }
        StateItem::Every {
            every,
            guard,
            body,
            span,
        } => {
            validate_duration(*every, *span)?;
            if let Some(guard) = guard {
                validate_expr(guard, catalog, *span)?;
            }
            validate_block(body, catalog)
        }
        StateItem::After {
            after,
            guard,
            target,
            body,
            span,
        } => {
            validate_duration(*after, *span)?;
            if let Some(guard) = guard {
                validate_expr(guard, catalog, *span)?;
            }
            if let Some(target) = target {
                if !states.contains(target) {
                    return Err(Diagnostic::validation(
                        *span,
                        format!("transição para state inexistente: {target}"),
                    ));
                }
            }
            if let Some(body) = body {
                validate_block(body, catalog)?;
            }
            Ok(())
        }
    }
}

fn validate_timer(
    timer: &TimerDecl,
    states: &BTreeSet<String>,
    catalog: &SymbolCatalog,
) -> Result<(), Diagnostic> {
    if let Some(every) = timer.every {
        validate_duration(every, timer.span)?;
    }
    if let Some(after) = timer.after {
        validate_duration(after, timer.span)?;
    }
    if let Some(guard) = &timer.guard {
        validate_expr(guard, catalog, timer.span)?;
    }
    if let Some(target) = &timer.target {
        if !states.contains(target) {
            return Err(Diagnostic::validation(
                timer.span,
                format!("transição para state inexistente: {target}"),
            ));
        }
    }
    if let Some(body) = &timer.body {
        validate_block(body, catalog)?;
    }
    Ok(())
}

fn validate_duration(duration: Duration, span: crate::span::Span) -> Result<(), Diagnostic> {
    if !duration.value.is_finite() || duration.value <= 0.0 {
        return Err(Diagnostic::validation(
            span,
            "duração deve ser finita e positiva",
        ));
    }
    Ok(())
}

fn validate_block(block: &Block, catalog: &SymbolCatalog) -> Result<(), Diagnostic> {
    for statement in &block.statements {
        match statement {
            Stmt::Let {
                value,
                fallback,
                span,
                ..
            } => {
                validate_expr(value, catalog, *span)?;
                if let Some(fallback) = fallback {
                    validate_block(fallback, catalog)?;
                }
            }
            Stmt::Assign {
                target,
                value,
                span,
            } => {
                validate_expr(target, catalog, *span)?;
                validate_expr(value, catalog, *span)?;
            }
            Stmt::Return { value, span } => {
                if let Some(value) = value {
                    validate_expr(value, catalog, *span)?;
                }
            }
            Stmt::If {
                condition,
                then_block,
                else_block,
                span,
            } => {
                validate_expr(condition, catalog, *span)?;
                validate_block(then_block, catalog)?;
                if let Some(else_block) = else_block {
                    validate_block(else_block, catalog)?;
                }
            }
            Stmt::For {
                iterable,
                body,
                span,
                ..
            } => {
                validate_expr(iterable, catalog, *span)?;
                validate_block(body, catalog)?;
            }
            Stmt::Transaction {
                guard,
                body,
                else_block,
                span,
            } => {
                if let Some(guard) = guard {
                    validate_expr(guard, catalog, *span)?;
                }
                validate_block(body, catalog)?;
                if let Some(else_block) = else_block {
                    validate_block(else_block, catalog)?;
                }
            }
            Stmt::Expr { expr, span } => validate_expr(expr, catalog, *span)?,
        }
    }
    Ok(())
}

fn validate_expr(
    expr: &Expr,
    catalog: &SymbolCatalog,
    span: crate::span::Span,
) -> Result<(), Diagnostic> {
    match expr {
        Expr::Symbol(symbol) => {
            if symbol.namespace.is_empty() || symbol.name.is_empty() {
                return Err(Diagnostic::validation(span, "símbolo EBL incompleto"));
            }
            if !catalog.allows_namespace(&symbol.namespace) {
                return Err(Diagnostic::validation(
                    span,
                    format!("namespace de símbolo desconhecido: {}", symbol.namespace),
                ));
            }
            if let Some(custom) = &symbol.custom {
                if custom.is_empty() {
                    return Err(Diagnostic::validation(span, "custom(...) vazio"));
                }
            } else if symbol.name == "custom" {
                return Err(Diagnostic::validation(
                    span,
                    "custom exige custom(\"namespace:valor\")",
                ));
            } else if !catalog.allows_value(&symbol.namespace, &symbol.name) {
                return Err(Diagnostic::validation(
                    span,
                    format!(
                        "valor de símbolo desconhecido: {}::{}",
                        symbol.namespace, symbol.name
                    ),
                ));
            }
            Ok(())
        }
        Expr::Member { object, .. } => validate_expr(object, catalog, span),
        Expr::Call { callee, args } => {
            validate_expr(callee, catalog, span)?;
            for arg in args {
                validate_expr(&arg.value, catalog, span)?;
            }
            Ok(())
        }
        Expr::Unary { value, .. } => validate_expr(value, catalog, span),
        Expr::Binary { left, right, .. } => {
            validate_expr(left, catalog, span)?;
            validate_expr(right, catalog, span)
        }
        Expr::Optional(value) | Expr::Group(value) => validate_expr(value, catalog, span),
        Expr::Number { .. } | Expr::String(_) | Expr::Bool(_) | Expr::Ident(_) => Ok(()),
    }
}
