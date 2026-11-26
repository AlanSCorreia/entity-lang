//! EBL evaluator and tick scheduler.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::ebl::{
    Arg, BinaryOp, Block, Duration, EblModule, EventHandler, Expr, Phase, StateItem, Stmt, UnaryOp,
};
use crate::span::Span;

use super::host::{BehaviorHost, CallArg, Command, CommandTarget};
use super::value::Value;
use super::{
    duration_to_ticks, effective_phase, initial_state_timers, priority_value, timer_due, Event,
    HandlerReport, Instance, Runtime, RuntimeError, TickReport, TimerKind, TraceEvent, Transition,
    TransitionReason,
};

#[derive(Default)]
struct Frame {
    memory: BTreeMap<String, Value>,
    commands: super::CommandBuffer,
}

struct Budget {
    limit: u32,
    spent: u32,
}

impl Budget {
    fn new(limit: u32) -> Self {
        Self { limit, spent: 0 }
    }

    fn charge(&mut self, span: Span) -> Result<(), RuntimeError> {
        if self.limit != 0 && self.spent >= self.limit {
            return Err(RuntimeError::BudgetExceeded {
                limit: self.limit,
                spent: self.spent,
                span,
            });
        }
        self.spent = self.spent.saturating_add(1);
        Ok(())
    }
}

enum Flow {
    Continue,
    Return(Value),
}

enum Step {
    Continue,
    Stop,
    Transition,
}

struct HandlerOutcome {
    ran: bool,
    result: Option<Value>,
}

pub(super) struct Executor<'a, H: BehaviorHost> {
    runtime: &'a Runtime,
    instance: &'a mut Instance,
    host: &'a mut H,
    module: Arc<EblModule>,
    budget: Budget,
    frames: Vec<Frame>,
    locals: Vec<BTreeMap<String, Value>>,
    handlers: Vec<HandlerReport>,
    transitions: Vec<Transition>,
    trace: Vec<TraceEvent>,
    trace_enabled: bool,
}

impl<'a, H: BehaviorHost> Executor<'a, H> {
    pub(super) fn new(runtime: &'a Runtime, instance: &'a mut Instance, host: &'a mut H) -> Self {
        let module = Arc::clone(&instance.module);
        let budget = Budget::new(runtime.config().instruction_budget);
        Self {
            runtime,
            instance,
            host,
            module,
            budget,
            frames: vec![Frame::default()],
            locals: Vec::new(),
            handlers: Vec::new(),
            transitions: Vec::new(),
            trace: Vec::new(),
            trace_enabled: runtime.config().trace,
        }
    }

    fn trace(&mut self, event: impl FnOnce() -> TraceEvent) {
        if self.trace_enabled {
            self.trace.push(event());
        }
    }

    pub(super) fn run_tick(&mut self) -> Result<TickReport, RuntimeError> {
        self.instance.tick = self.instance.tick.saturating_add(1);
        let now = self.instance.tick;

        if self.instance.pending_enter {
            if let Some(index) = self.instance.state_index {
                if self.trace_enabled {
                    if let Some(state) = self.instance.state.clone() {
                        self.trace.push(TraceEvent::StateEnter { state });
                    }
                }
                self.run_on_enter(index)?;
            }
            self.instance.pending_enter = false;
        }

        self.dispatch_events(Phase::Pre)?;
        let transitioned = self.run_state(now)?;
        if !transitioned {
            let _ = self.run_module_timers(now)?;
        }
        self.dispatch_events(Phase::Post)?;
        self.instance.events.clear();

        let Some(root) = self.frames.pop() else {
            return Err(RuntimeError::InvalidModule {
                message: "frame raiz ausente".to_string(),
                span: None,
            });
        };
        if !self.frames.is_empty() {
            return Err(RuntimeError::InvalidModule {
                message: "transação não finalizada".to_string(),
                span: None,
            });
        }
        self.instance.memory.extend(root.memory);

        Ok(TickReport {
            module: self.module.id.clone(),
            tick: now,
            state: self.instance.state.clone(),
            transitions: std::mem::take(&mut self.transitions),
            commands: root.commands.into_commands(),
            handlers: std::mem::take(&mut self.handlers),
            instructions: self.budget.spent,
            trace: std::mem::take(&mut self.trace),
        })
    }

    pub(super) fn finish_spawn(mut self) -> Result<BTreeMap<String, Value>, RuntimeError> {
        if self.frames.len() != 1 {
            return Err(RuntimeError::InvalidModule {
                message: "transação aberta durante spawn".to_string(),
                span: None,
            });
        }
        let Some(root) = self.frames.pop() else {
            return Err(RuntimeError::InvalidModule {
                message: "frame raiz ausente".to_string(),
                span: None,
            });
        };
        Ok(root.memory)
    }

    fn run_on_enter(&mut self, index: usize) -> Result<(), RuntimeError> {
        let module = Arc::clone(&self.module);
        for item in &module.states[index].items {
            if let StateItem::OnEnter(block) = item {
                let _ = self.exec_block(block)?;
            }
        }
        Ok(())
    }

    fn run_on_exit(&mut self, index: usize) -> Result<(), RuntimeError> {
        let module = Arc::clone(&self.module);
        for item in &module.states[index].items {
            if let StateItem::OnExit(block) = item {
                let _ = self.exec_block(block)?;
            }
        }
        Ok(())
    }

    fn transition_to(
        &mut self,
        target: &str,
        now: u64,
        span: Span,
        reason: TransitionReason,
    ) -> Result<(), RuntimeError> {
        let module = Arc::clone(&self.module);
        let Some(target_index) = module.states.iter().position(|state| state.name == target) else {
            return Err(RuntimeError::InvalidModule {
                message: format!("state inexistente: {target}"),
                span: Some(span),
            });
        };
        let from = self.instance.state.clone().unwrap_or_default();
        self.trace(|| TraceEvent::StateExit {
            state: from.clone(),
        });
        if let Some(current_index) = self.instance.state_index {
            self.run_on_exit(current_index)?;
        }
        self.instance.state = Some(target.to_string());
        self.instance.state_index = Some(target_index);
        self.instance.state_timers =
            initial_state_timers(&module.states[target_index], self.runtime.config(), now);
        self.instance.pending_enter = false;
        self.trace(|| TraceEvent::Transition {
            from: from.clone(),
            to: target.to_string(),
            reason,
        });
        self.trace(|| TraceEvent::StateEnter {
            state: target.to_string(),
        });
        self.run_on_enter(target_index)?;
        self.transitions.push(Transition {
            from,
            to: target.to_string(),
        });
        Ok(())
    }

    fn run_state(&mut self, now: u64) -> Result<bool, RuntimeError> {
        let Some(state_index) = self.instance.state_index else {
            return Ok(false);
        };
        let module = Arc::clone(&self.module);
        let Some(state) = module.states.get(state_index) else {
            return Err(RuntimeError::InvalidModule {
                message: "state atual inválido".to_string(),
                span: None,
            });
        };
        for (index, item) in state.items.iter().enumerate() {
            match self.run_state_item(item, Some(index), now)? {
                Step::Continue => {}
                Step::Stop => return Ok(false),
                Step::Transition => return Ok(true),
            }
        }
        Ok(false)
    }

    fn run_state_item(
        &mut self,
        item: &StateItem,
        timer_index: Option<usize>,
        now: u64,
    ) -> Result<Step, RuntimeError> {
        let span = match item {
            StateItem::OnEnter(block) | StateItem::OnExit(block) => block.span,
            StateItem::When { span, .. }
            | StateItem::Every { span, .. }
            | StateItem::After { span, .. } => *span,
        };
        self.budget.charge(span)?;
        match item {
            StateItem::OnEnter(_) | StateItem::OnExit(_) => Ok(Step::Continue),
            StateItem::When {
                guard,
                target,
                body,
                else_item,
                span,
            } => {
                if self.eval_expr(guard, *span)?.truthy() {
                    if let Some(target) = target {
                        self.transition_to(target, now, *span, TransitionReason::When)?;
                        Ok(Step::Transition)
                    } else if let Some(body) = body {
                        self.exec_step_block(body)
                    } else {
                        Ok(Step::Continue)
                    }
                } else if let Some(else_item) = else_item {
                    self.run_state_item(else_item, None, now)
                } else {
                    Ok(Step::Continue)
                }
            }
            StateItem::Every {
                every,
                guard,
                body,
                span,
            } => {
                let Some(timer_index) = timer_index else {
                    return Err(RuntimeError::type_error(*span, "timer every sem slot"));
                };
                if !timer_due(&self.instance.state_timers, timer_index, now) {
                    return Ok(Step::Continue);
                }
                let guard_ok = match guard {
                    Some(guard) => self.eval_expr(guard, *span)?.truthy(),
                    None => true,
                };
                let step = if guard_ok {
                    self.trace(|| TraceEvent::TimerFired {
                        kind: TimerKind::StateEvery,
                        index: timer_index,
                    });
                    self.exec_step_block(body)?
                } else {
                    Step::Continue
                };
                self.reschedule_state_every(timer_index, *every, now);
                Ok(step)
            }
            StateItem::After {
                guard,
                target,
                body,
                span,
                ..
            } => {
                let Some(timer_index) = timer_index else {
                    return Err(RuntimeError::type_error(*span, "timer after sem slot"));
                };
                if !timer_due(&self.instance.state_timers, timer_index, now) {
                    return Ok(Step::Continue);
                }
                let guard_ok = match guard {
                    Some(guard) => self.eval_expr(guard, *span)?.truthy(),
                    None => true,
                };
                if !guard_ok {
                    return Ok(Step::Continue);
                }
                self.trace(|| TraceEvent::TimerFired {
                    kind: TimerKind::StateAfter,
                    index: timer_index,
                });
                if let Some(target) = target {
                    self.transition_to(target, now, *span, TransitionReason::After)?;
                    return Ok(Step::Transition);
                }
                let step = if let Some(body) = body {
                    self.exec_step_block(body)?
                } else {
                    Step::Continue
                };
                self.deactivate_state_timer(timer_index);
                Ok(step)
            }
        }
    }

    fn run_module_timers(&mut self, now: u64) -> Result<bool, RuntimeError> {
        let module = Arc::clone(&self.module);
        for (index, timer) in module.timers.iter().enumerate() {
            self.budget.charge(timer.span)?;
            if !timer_due(&self.instance.module_timers, index, now) {
                continue;
            }
            let guard_ok = match &timer.guard {
                Some(guard) => self.eval_expr(guard, timer.span)?.truthy(),
                None => true,
            };
            if !guard_ok {
                if let Some(every) = timer.every {
                    self.reschedule_module_every(index, every, now);
                }
                continue;
            }
            if timer.every.is_some() {
                self.trace(|| TraceEvent::TimerFired {
                    kind: TimerKind::ModuleEvery,
                    index,
                });
            }
            if timer.after.is_some() {
                self.trace(|| TraceEvent::TimerFired {
                    kind: TimerKind::ModuleAfter,
                    index,
                });
            }
            if let Some(target) = &timer.target {
                if let Some(every) = timer.every {
                    self.reschedule_module_every(index, every, now);
                }
                if timer.after.is_some() {
                    self.deactivate_module_timer(index);
                }
                self.transition_to(target, now, timer.span, TransitionReason::ModuleTimer)?;
                return Ok(true);
            }
            if let Some(body) = &timer.body {
                let step = self.exec_step_block(body)?;
                if let Some(every) = timer.every {
                    self.reschedule_module_every(index, every, now);
                }
                if timer.after.is_some() {
                    self.deactivate_module_timer(index);
                }
                if matches!(step, Step::Stop) {
                    return Ok(false);
                }
            } else {
                if let Some(every) = timer.every {
                    self.reschedule_module_every(index, every, now);
                }
                if timer.after.is_some() {
                    self.deactivate_module_timer(index);
                }
            }
        }
        Ok(false)
    }

    fn dispatch_events(&mut self, phase: Phase) -> Result<(), RuntimeError> {
        let module = Arc::clone(&self.module);
        let event_count = self.instance.events.len();
        for event_index in 0..event_count {
            let Some(event) = self.instance.events.get(event_index).cloned() else {
                continue;
            };
            let mut matching: Vec<(usize, i32)> = module
                .handlers
                .iter()
                .enumerate()
                .filter(|(_, handler)| {
                    handler.event == event.name && effective_phase(handler.phase) == phase
                })
                .map(|(index, handler)| (index, priority_value(handler.priority.as_ref())))
                .collect();
            matching.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));

            for (handler_index, _) in matching {
                let Some(handler) = module.handlers.get(handler_index) else {
                    continue;
                };
                self.budget.charge(handler.span)?;
                let spent_before = self.budget.spent;
                self.trace(|| TraceEvent::HandlerStart {
                    handler: handler_index,
                    event: event.name.clone(),
                    phase,
                });
                let outcome = self.exec_handler(&event, handler)?;
                let instructions = self.budget.spent.saturating_sub(spent_before);
                self.trace(|| TraceEvent::HandlerEnd {
                    handler: handler_index,
                    instructions,
                    result: outcome.result.clone(),
                });
                if outcome.ran {
                    self.handlers.push(HandlerReport {
                        event: event.name.clone(),
                        handler: handler_index,
                        phase,
                        instructions,
                        result: outcome.result,
                    });
                }
            }
        }
        Ok(())
    }

    fn exec_handler(
        &mut self,
        event: &Event,
        handler: &EventHandler,
    ) -> Result<HandlerOutcome, RuntimeError> {
        self.push_scope();
        for (index, param) in handler.params.iter().enumerate() {
            let value = event.args.get(index).cloned().unwrap_or(Value::Null);
            if let Some(scope) = self.locals.last_mut() {
                scope.insert(param.name.clone(), value);
            }
        }
        let guard_result = match &handler.guard {
            Some(guard) => self
                .eval_expr(guard, handler.span)
                .map(|value| value.truthy()),
            None => Ok(true),
        };
        let guard_ok = match guard_result {
            Ok(value) => value,
            Err(error) => {
                self.pop_scope();
                return Err(error);
            }
        };
        let body_result = if guard_ok {
            self.exec_block(&handler.body)
        } else {
            Ok(Flow::Continue)
        };
        self.pop_scope();
        match body_result? {
            Flow::Continue => Ok(HandlerOutcome {
                ran: guard_ok,
                result: None,
            }),
            Flow::Return(value) => Ok(HandlerOutcome {
                ran: guard_ok,
                result: Some(value),
            }),
        }
    }

    fn exec_step_block(&mut self, block: &Block) -> Result<Step, RuntimeError> {
        match self.exec_block(block)? {
            Flow::Continue => Ok(Step::Continue),
            Flow::Return(_) => Ok(Step::Stop),
        }
    }

    fn exec_block(&mut self, block: &Block) -> Result<Flow, RuntimeError> {
        self.push_scope();
        let result = self.exec_statements(&block.statements);
        self.pop_scope();
        result
    }

    fn exec_statements(&mut self, statements: &[Stmt]) -> Result<Flow, RuntimeError> {
        for statement in statements {
            match self.exec_stmt(statement)? {
                Flow::Continue => {}
                flow @ Flow::Return(_) => return Ok(flow),
            }
        }
        Ok(Flow::Continue)
    }

    fn exec_stmt(&mut self, statement: &Stmt) -> Result<Flow, RuntimeError> {
        self.budget.charge(statement_span(statement))?;
        match statement {
            Stmt::Let {
                name,
                value,
                fallback,
                span,
            } => {
                let value = self.eval_expr(value, *span)?;
                if value.is_null() {
                    if let Some(fallback) = fallback {
                        match self.exec_block(fallback)? {
                            Flow::Return(result) => return Ok(Flow::Return(result)),
                            Flow::Continue => {}
                        }
                    }
                }
                if let Some(scope) = self.locals.last_mut() {
                    scope.insert(name.clone(), value);
                }
                Ok(Flow::Continue)
            }
            Stmt::Assign {
                target,
                value,
                span,
            } => {
                let value = self.eval_expr(value, *span)?;
                self.assign(target, value, *span)?;
                Ok(Flow::Continue)
            }
            Stmt::Return { value, span } => {
                let value = match value {
                    Some(value) => self.eval_expr(value, *span)?,
                    None => Value::Null,
                };
                Ok(Flow::Return(value))
            }
            Stmt::If {
                condition,
                then_block,
                else_block,
                span,
            } => {
                if self.eval_expr(condition, *span)?.truthy() {
                    self.exec_block(then_block)
                } else if let Some(else_block) = else_block {
                    self.exec_block(else_block)
                } else {
                    Ok(Flow::Continue)
                }
            }
            Stmt::For {
                binding,
                iterable,
                body,
                span,
            } => {
                let iterable = self.eval_expr(iterable, *span)?;
                let values = match iterable {
                    Value::List(values) => values,
                    Value::Null => return Ok(Flow::Continue),
                    other => {
                        return Err(RuntimeError::type_error(
                            *span,
                            format!("for espera lista, recebeu {}", other.type_name()),
                        ))
                    }
                };
                for value in values {
                    self.push_scope();
                    if let Some(scope) = self.locals.last_mut() {
                        scope.insert(binding.clone(), value);
                    }
                    let flow = self.exec_block(body);
                    self.pop_scope();
                    match flow? {
                        Flow::Continue => {}
                        Flow::Return(value) => return Ok(Flow::Return(value)),
                    }
                }
                Ok(Flow::Continue)
            }
            Stmt::Transaction {
                guard,
                body,
                else_block,
                span,
            } => self.exec_transaction(guard.as_ref(), body, else_block.as_ref(), *span),
            Stmt::Expr { expr, span } => {
                let _ = self.eval_expr(expr, *span)?;
                Ok(Flow::Continue)
            }
        }
    }

    fn exec_transaction(
        &mut self,
        guard: Option<&Expr>,
        body: &Block,
        else_block: Option<&Block>,
        span: Span,
    ) -> Result<Flow, RuntimeError> {
        if let Some(guard) = guard {
            if !self.eval_expr(guard, span)?.truthy() {
                return match else_block {
                    Some(else_block) => self.exec_block(else_block),
                    None => Ok(Flow::Continue),
                };
            }
        }

        self.frames.push(Frame::default());
        let result = self.exec_block(body);
        match result {
            Ok(flow) => {
                self.commit_frame();
                Ok(flow)
            }
            Err(RuntimeError::Host {
                error,
                span: host_span,
            }) => {
                self.rollback_frame();
                match else_block {
                    Some(else_block) => self.exec_block(else_block),
                    None => Err(RuntimeError::Host {
                        error,
                        span: host_span,
                    }),
                }
            }
            Err(other) => {
                self.rollback_frame();
                Err(other)
            }
        }
    }

    pub(super) fn eval_expr(&mut self, expr: &Expr, span: Span) -> Result<Value, RuntimeError> {
        self.budget.charge(span)?;
        match expr {
            Expr::Number { value, .. } => Ok(Value::Number(*value)),
            Expr::String(value) => Ok(Value::String(value.clone())),
            Expr::Bool(value) => Ok(Value::Bool(*value)),
            Expr::Ident(name) => self.resolve_ident(name, span),
            Expr::Symbol(symbol) => Ok(Value::Symbol(symbol.clone())),
            Expr::Member { object, member } => {
                let receiver = self.eval_expr(object, span)?;
                if receiver.is_null() {
                    return Ok(Value::Null);
                }
                self.host
                    .get_member(self.instance.entity, &receiver, member)
                    .map_err(|error| RuntimeError::host(error, span))
            }
            Expr::Call { callee, args } => self.eval_call(callee, args, span),
            Expr::Unary { op, value } => {
                let value = self.eval_expr(value, span)?;
                match op {
                    UnaryOp::Not => Ok(Value::Bool(!value.truthy())),
                    UnaryOp::Negate => value
                        .as_number()
                        .map(|number| Value::Number(-number))
                        .ok_or_else(|| {
                            RuntimeError::type_error(
                                span,
                                format!("negate espera número, recebeu {}", value.type_name()),
                            )
                        }),
                }
            }
            Expr::Binary { op, left, right } => self.eval_binary(*op, left, right, span),
            Expr::Optional(value) => Ok(Value::Bool(!self.eval_expr(value, span)?.is_null())),
            Expr::Group(value) => self.eval_expr(value, span),
        }
    }

    fn eval_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        match op {
            BinaryOp::And => {
                let left = self.eval_expr(left, span)?;
                if !left.truthy() {
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(self.eval_expr(right, span)?.truthy()))
            }
            BinaryOp::Or => {
                let left = self.eval_expr(left, span)?;
                if left.truthy() {
                    return Ok(Value::Bool(true));
                }
                Ok(Value::Bool(self.eval_expr(right, span)?.truthy()))
            }
            BinaryOp::Add => self.eval_add(left, right, span),
            BinaryOp::Subtract => self.eval_numeric_binary(left, right, span, "-", |a, b| a - b),
            BinaryOp::Multiply => self.eval_numeric_binary(left, right, span, "*", |a, b| a * b),
            BinaryOp::Divide => self.eval_numeric_binary(left, right, span, "/", |a, b| a / b),
            BinaryOp::Modulo => self.eval_numeric_binary(left, right, span, "%", |a, b| a % b),
            BinaryOp::Equal => {
                let left = self.eval_expr(left, span)?;
                let right = self.eval_expr(right, span)?;
                Ok(Value::Bool(left == right))
            }
            BinaryOp::NotEqual => {
                let left = self.eval_expr(left, span)?;
                let right = self.eval_expr(right, span)?;
                Ok(Value::Bool(left != right))
            }
            BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
                self.eval_comparison(op, left, right, span)
            }
        }
    }

    fn eval_add(&mut self, left: &Expr, right: &Expr, span: Span) -> Result<Value, RuntimeError> {
        let left = self.eval_expr(left, span)?;
        let right = self.eval_expr(right, span)?;
        match (left, right) {
            (Value::Number(left), Value::Number(right)) => Ok(Value::Number(left + right)),
            (Value::String(left), Value::String(right)) => {
                Ok(Value::String(format!("{left}{right}")))
            }
            (left, right) => Err(RuntimeError::type_error(
                span,
                format!(
                    "+ não definido para {} e {}",
                    left.type_name(),
                    right.type_name()
                ),
            )),
        }
    }

    fn eval_numeric_binary(
        &mut self,
        left: &Expr,
        right: &Expr,
        span: Span,
        symbol: &str,
        operation: impl FnOnce(f32, f32) -> f32,
    ) -> Result<Value, RuntimeError> {
        let left = self.eval_expr(left, span)?;
        let right = self.eval_expr(right, span)?;
        let Some(left_number) = left.as_number() else {
            return Err(RuntimeError::type_error(
                span,
                format!("{symbol} espera números, recebeu {}", left.type_name()),
            ));
        };
        let Some(right_number) = right.as_number() else {
            return Err(RuntimeError::type_error(
                span,
                format!("{symbol} espera números, recebeu {}", right.type_name()),
            ));
        };
        if matches!(symbol, "/" | "%") && right_number == 0.0 {
            return Err(RuntimeError::type_error(
                span,
                format!("divisão por zero em {symbol}"),
            ));
        }
        Ok(Value::Number(operation(left_number, right_number)))
    }

    fn eval_comparison(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let left = self.eval_expr(left, span)?;
        let right = self.eval_expr(right, span)?;
        let ordering = match (&left, &right) {
            (Value::Number(left), Value::Number(right)) => left
                .partial_cmp(right)
                .ok_or_else(|| RuntimeError::type_error(span, "comparação com NaN"))?,
            (Value::String(left), Value::String(right)) => left.cmp(right),
            _ => {
                return Err(RuntimeError::type_error(
                    span,
                    format!(
                        "comparação não definida para {} e {}",
                        left.type_name(),
                        right.type_name()
                    ),
                ))
            }
        };
        let result = match op {
            BinaryOp::Less => ordering.is_lt(),
            BinaryOp::LessEqual => ordering.is_le(),
            BinaryOp::Greater => ordering.is_gt(),
            BinaryOp::GreaterEqual => ordering.is_ge(),
            _ => {
                return Err(RuntimeError::type_error(
                    span,
                    "operador de comparação inválido",
                ))
            }
        };
        Ok(Value::Bool(result))
    }

    fn eval_call(
        &mut self,
        callee: &Expr,
        args: &[Arg],
        span: Span,
    ) -> Result<Value, RuntimeError> {
        let module = Arc::clone(&self.module);
        if let Expr::Member { object, member } = callee {
            if let Expr::Ident(name) = object.as_ref() {
                if let Some(sense) = module.senses.iter().find(|sense| sense.name == *name) {
                    let args = self.eval_args(args, span)?;
                    return self
                        .host
                        .call_sense(self.instance.entity, sense, member, &args)
                        .map_err(|error| RuntimeError::host(error, span));
                }
            }
        }

        match callee {
            Expr::Ident(name) => {
                let args = self.eval_args(args, span)?;
                let entity = self.instance.entity;
                let Some(frame) = self.frames.last_mut() else {
                    return Err(RuntimeError::InvalidModule {
                        message: "frame raiz ausente".to_string(),
                        span: None,
                    });
                };
                self.host
                    .call_function(entity, name, &args, &mut frame.commands)
                    .map_err(|error| RuntimeError::host(error, span))
            }
            Expr::Member { object, member } => {
                let receiver = self.eval_expr(object, span)?;
                let args = self.eval_args(args, span)?;
                let entity = self.instance.entity;
                let Some(frame) = self.frames.last_mut() else {
                    return Err(RuntimeError::InvalidModule {
                        message: "frame raiz ausente".to_string(),
                        span: None,
                    });
                };
                self.host
                    .call_method(entity, &receiver, member, &args, &mut frame.commands)
                    .map_err(|error| RuntimeError::host(error, span))
            }
            _ => Err(RuntimeError::type_error(span, "chamada inválida")),
        }
    }

    fn eval_args(&mut self, args: &[Arg], span: Span) -> Result<Vec<CallArg>, RuntimeError> {
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            values.push(CallArg {
                name: arg.name.clone(),
                value: self.eval_expr(&arg.value, span)?,
            });
        }
        Ok(values)
    }

    fn resolve_ident(&mut self, name: &str, span: Span) -> Result<Value, RuntimeError> {
        if name == "self" {
            return Ok(Value::Entity(self.instance.entity));
        }
        if let Some(value) = self
            .locals
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
        {
            return Ok(value);
        }
        if let Some(value) = self.read_memory(name) {
            return Ok(value);
        }
        self.host
            .resolve(self.instance.entity, name)
            .map_err(|error| RuntimeError::host(error, span))
    }

    fn assign(&mut self, target: &Expr, value: Value, span: Span) -> Result<(), RuntimeError> {
        match target {
            Expr::Ident(name) => {
                if let Some(scope) = self
                    .locals
                    .iter_mut()
                    .rev()
                    .find(|scope| scope.contains_key(name))
                {
                    scope.insert(name.clone(), value);
                    return Ok(());
                }
                if self.has_memory(name) {
                    return self.write_memory(name, value);
                }
                Err(RuntimeError::type_error(
                    span,
                    format!("atribuição para nome desconhecido: {name}"),
                ))
            }
            Expr::Member { .. } => {
                let (root, members) = flatten_target(target);
                let root = self.eval_expr(root, span)?;
                let target = CommandTarget {
                    root,
                    members: members.into_iter().map(str::to_string).collect(),
                };
                self.push_command(Command::Set { target, value });
                Ok(())
            }
            _ => Err(RuntimeError::type_error(
                span,
                "alvo de atribuição inválido",
            )),
        }
    }

    pub(super) fn write_memory(&mut self, name: &str, value: Value) -> Result<(), RuntimeError> {
        let Some(frame) = self.frames.last_mut() else {
            return Err(RuntimeError::InvalidModule {
                message: "frame raiz ausente".to_string(),
                span: None,
            });
        };
        frame.memory.insert(name.to_string(), value);
        Ok(())
    }

    fn read_memory(&self, name: &str) -> Option<Value> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.memory.get(name).cloned())
            .or_else(|| self.instance.memory.get(name).cloned())
    }

    fn has_memory(&self, name: &str) -> bool {
        self.instance.memory.contains_key(name)
            || self
                .frames
                .iter()
                .any(|frame| frame.memory.contains_key(name))
    }

    fn push_command(&mut self, command: Command) {
        if let Some(frame) = self.frames.last_mut() {
            frame.commands.push(command);
        }
    }

    fn commit_frame(&mut self) {
        if self.frames.len() <= 1 {
            return;
        }
        let Some(frame) = self.frames.pop() else {
            return;
        };
        if let Some(parent) = self.frames.last_mut() {
            parent.memory.extend(frame.memory);
            parent.commands.append(frame.commands.into_commands());
        }
    }

    fn rollback_frame(&mut self) {
        if self.frames.len() > 1 {
            let _ = self.frames.pop();
        }
    }

    fn push_scope(&mut self) {
        self.locals.push(BTreeMap::new());
    }

    fn pop_scope(&mut self) {
        let _ = self.locals.pop();
    }

    fn reschedule_state_every(&mut self, index: usize, every: Duration, now: u64) {
        let period = duration_to_ticks(every, self.runtime.config().ticks_per_second);
        if let Some(slot) = self.instance.state_timers.get_mut(index) {
            slot.next_tick = now.saturating_add(period);
        }
    }

    fn deactivate_state_timer(&mut self, index: usize) {
        if let Some(slot) = self.instance.state_timers.get_mut(index) {
            slot.active = false;
        }
    }

    fn reschedule_module_every(&mut self, index: usize, every: Duration, now: u64) {
        let period = duration_to_ticks(every, self.runtime.config().ticks_per_second);
        if let Some(slot) = self.instance.module_timers.get_mut(index) {
            slot.next_tick = now.saturating_add(period);
        }
    }

    fn deactivate_module_timer(&mut self, index: usize) {
        if let Some(slot) = self.instance.module_timers.get_mut(index) {
            slot.active = false;
        }
    }
}

fn statement_span(statement: &Stmt) -> Span {
    match statement {
        Stmt::Let { span, .. }
        | Stmt::Assign { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::If { span, .. }
        | Stmt::For { span, .. }
        | Stmt::Transaction { span, .. }
        | Stmt::Expr { span, .. } => *span,
    }
}

fn flatten_target(expr: &Expr) -> (&Expr, Vec<&str>) {
    let mut members = Vec::new();
    let mut current = expr;
    while let Expr::Member { object, member } = current {
        members.push(member.as_str());
        current = object;
    }
    members.reverse();
    (current, members)
}
