//! Deterministic EBL runtime.
//!
//! The runtime is engine-agnostic. Reads go through [`BehaviorHost`]; actions and
//! host writes are emitted as [`Command`] values and applied by the game after a
//! successful tick.
//!
//! Determinism rules:
//! - ticks are integer based; durations are converted to ticks with `ceil`;
//! - state items, module timers and event handlers always run in declaration
//!   order when no priority is specified;
//! - memory uses [`std::collections::BTreeMap`];
//! - event handlers are stably sorted by `(phase, priority desc, declaration)`.

mod eval;
mod host;
mod value;

pub use host::{BehaviorHost, CallArg, Command, CommandBuffer, CommandTarget, HostError};
pub use value::{EntityId, Value};

/// Why a state transition happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransitionReason {
    /// A `when ... -> state` item matched.
    When,
    /// An `after ... -> state` timer fired.
    After,
    /// A module-level `after ... -> state` timer fired.
    ModuleTimer,
}

/// Timer category recorded by the trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerKind {
    /// State-level `every`.
    StateEvery,
    /// State-level `after`.
    StateAfter,
    /// Module-level `every`.
    ModuleEvery,
    /// Module-level `after`.
    ModuleAfter,
}

/// Optional execution trace event.
#[derive(Clone, Debug, PartialEq)]
pub enum TraceEvent {
    /// A handler started.
    HandlerStart {
        /// Handler index in the module.
        handler: usize,
        /// Event name.
        event: String,
        /// Effective phase.
        phase: Phase,
    },
    /// A handler finished.
    HandlerEnd {
        /// Handler index in the module.
        handler: usize,
        /// Instructions spent by the handler (including its guard).
        instructions: u32,
        /// Handler result, when it returned a value.
        result: Option<Value>,
    },
    /// A state was entered.
    StateEnter {
        /// State name.
        state: String,
    },
    /// A state was exited.
    StateExit {
        /// State name.
        state: String,
    },
    /// A state transition happened.
    Transition {
        /// Previous state.
        from: String,
        /// New state.
        to: String,
        /// Cause.
        reason: TransitionReason,
    },
    /// A timer fired and its guard passed.
    TimerFired {
        /// Timer category.
        kind: TimerKind,
        /// Item/timer index in the module.
        index: usize,
    },
}

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;

use crate::ebl::{Duration, DurationUnit, EblModule, Phase, StateDecl, StateItem};
use crate::span::Span;

use eval::Executor;

/// Tick clock and instruction budget configuration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickConfig {
    /// Logical ticks per second used to convert `s` and `ms` durations.
    ///
    /// Values of `0` behave like `1`.
    pub ticks_per_second: u32,
    /// Maximum expression/statement evaluations per tick.
    ///
    /// `0` means unlimited.
    pub instruction_budget: u32,
    /// Collect [`TraceEvent`] values in [`TickReport::trace`].
    pub trace: bool,
}

impl Default for TickConfig {
    fn default() -> Self {
        Self {
            ticks_per_second: 60,
            instruction_budget: 10_000,
            trace: false,
        }
    }
}

/// Deterministic EBL runtime.
///
/// One [`Runtime`] can drive many [`Instance`] values. The runtime keeps only
/// configuration; all mutable state lives in the instance.
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    config: TickConfig,
}

impl Runtime {
    /// Creates a runtime with the given clock/budget configuration.
    pub fn new(config: TickConfig) -> Self {
        Self { config }
    }

    /// Returns the active configuration.
    pub fn config(&self) -> TickConfig {
        self.config
    }

    /// Spawns an instance from a shared module.
    ///
    /// Memory defaults are evaluated after the instance is created; they should
    /// be pure expressions. Commands emitted while evaluating defaults are
    /// discarded.
    pub fn spawn_shared<H: BehaviorHost>(
        &self,
        module: Arc<EblModule>,
        entity: EntityId,
        host: &mut H,
    ) -> Result<Instance, RuntimeError> {
        let state_index = module.states.iter().position(|state| state.default);
        let state = state_index.map(|index| module.states[index].name.clone());
        let state_timers = state_index
            .map(|index| initial_state_timers(&module.states[index], self.config, 0))
            .unwrap_or_default();
        let module_timers = initial_module_timers(&module, self.config);
        let mut instance = Instance {
            entity,
            module: Arc::clone(&module),
            state,
            state_index,
            memory: BTreeMap::new(),
            state_timers,
            module_timers,
            events: VecDeque::new(),
            tick: 0,
            pending_enter: state_index.is_some(),
            profile: None,
        };

        let mut executor = Executor::new(self, &mut instance, host);
        for memory in &module.memories {
            for field in &memory.fields {
                let value = match &field.default {
                    Some(default) => executor.eval_expr(default, field.span)?,
                    None => Value::Null,
                };
                executor.write_memory(&field.name, value)?;
            }
        }
        let memory = executor.finish_spawn()?;
        instance.memory = memory;
        Ok(instance)
    }

    /// Spawns an instance, cloning the module into an [`Arc`].
    pub fn spawn<H: BehaviorHost>(
        &self,
        module: &EblModule,
        entity: EntityId,
        host: &mut H,
    ) -> Result<Instance, RuntimeError> {
        self.spawn_shared(Arc::new(module.clone()), entity, host)
    }

    /// Runs one deterministic tick.
    ///
    /// On error, the instance is restored to its state before the tick: memory,
    /// timers, state, event queue and tick counter are unchanged.
    pub fn tick<H: BehaviorHost>(
        &self,
        instance: &mut Instance,
        host: &mut H,
    ) -> Result<TickReport, RuntimeError> {
        let snapshot = instance.snapshot();
        let result = {
            let mut executor = Executor::new(self, instance, host);
            executor.run_tick()
        };
        match result {
            Ok(report) => {
                if let Some(profile) = &mut instance.profile {
                    profile.record(&report);
                }
                Ok(report)
            }
            Err(error) => {
                instance.restore(snapshot);
                Err(error)
            }
        }
    }
}

/// One live behavior attached to a host entity.
#[derive(Clone, Debug)]
pub struct Instance {
    entity: EntityId,
    module: Arc<EblModule>,
    state: Option<String>,
    state_index: Option<usize>,
    memory: BTreeMap<String, Value>,
    state_timers: Vec<TimerSlot>,
    module_timers: Vec<TimerSlot>,
    events: VecDeque<Event>,
    tick: u64,
    pending_enter: bool,
    profile: Option<CostProfile>,
}

impl Instance {
    /// Returns the host entity.
    pub fn entity(&self) -> EntityId {
        self.entity
    }

    /// Returns the shared module.
    pub fn module(&self) -> &EblModule {
        &self.module
    }

    /// Returns the current state name, if the module has states.
    pub fn state(&self) -> Option<&str> {
        self.state.as_deref()
    }

    /// Returns the committed memory.
    pub fn memory(&self) -> &BTreeMap<String, Value> {
        &self.memory
    }

    /// Replaces committed memory, for host-side persistence.
    ///
    /// The host is responsible for serializing/deserializing the map.
    pub fn restore_memory(&mut self, memory: BTreeMap<String, Value>) {
        self.memory = memory;
    }

    /// Returns the last completed tick.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Queues an event for the next tick.
    pub fn send(&mut self, event: Event) {
        self.events.push_back(event);
    }

    /// Starts (or restarts) per-handler cost profiling.
    pub fn enable_profiling(&mut self) {
        self.profile = Some(CostProfile::new(self.module.id.clone()));
    }

    /// Stops profiling and discards accumulated counters.
    pub fn disable_profiling(&mut self) {
        self.profile = None;
    }

    /// Returns the current cost profile, if profiling is enabled.
    pub fn profile(&self) -> Option<&CostProfile> {
        self.profile.as_ref()
    }

    /// Removes and returns the current profile.
    pub fn take_profile(&mut self) -> Option<CostProfile> {
        self.profile.take()
    }

    /// Clears the current profile counters, keeping profiling enabled.
    pub fn reset_profile(&mut self) {
        if let Some(profile) = &mut self.profile {
            profile.reset();
        }
    }

    /// Returns the queued events.
    pub fn queued_events(&self) -> &VecDeque<Event> {
        &self.events
    }

    fn snapshot(&self) -> InstanceSnapshot {
        InstanceSnapshot {
            state: self.state.clone(),
            state_index: self.state_index,
            state_timers: self.state_timers.clone(),
            module_timers: self.module_timers.clone(),
            events: self.events.clone(),
            tick: self.tick,
            pending_enter: self.pending_enter,
        }
    }

    fn restore(&mut self, snapshot: InstanceSnapshot) {
        self.state = snapshot.state;
        self.state_index = snapshot.state_index;
        self.state_timers = snapshot.state_timers;
        self.module_timers = snapshot.module_timers;
        self.events = snapshot.events;
        self.tick = snapshot.tick;
        self.pending_enter = snapshot.pending_enter;
    }
}

#[derive(Clone, Debug)]
struct InstanceSnapshot {
    state: Option<String>,
    state_index: Option<usize>,
    state_timers: Vec<TimerSlot>,
    module_timers: Vec<TimerSlot>,
    events: VecDeque<Event>,
    tick: u64,
    pending_enter: bool,
}

#[derive(Clone, Debug)]
struct TimerSlot {
    next_tick: u64,
    active: bool,
}

impl TimerSlot {
    fn new(delay: u64, active: bool) -> Self {
        Self {
            next_tick: delay,
            active,
        }
    }

    fn inactive() -> Self {
        Self {
            next_tick: 0,
            active: false,
        }
    }
}

/// Event delivered to module handlers.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Event name.
    pub name: String,
    /// Positional arguments.
    pub args: Vec<Value>,
}

impl Event {
    /// Creates an event without arguments.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            args: Vec::new(),
        }
    }

    /// Adds a positional argument.
    #[must_use]
    pub fn with_arg(mut self, value: impl Into<Value>) -> Self {
        self.args.push(value.into());
        self
    }

    /// Adds several positional arguments.
    #[must_use]
    pub fn with_args(mut self, values: impl IntoIterator<Item = Value>) -> Self {
        self.args.extend(values);
        self
    }
}

/// State transition recorded during a tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    /// State left by the transition.
    pub from: String,
    /// State entered by the transition.
    pub to: String,
}

/// Result of one executed event handler.
#[derive(Clone, Debug, PartialEq)]
pub struct HandlerReport {
    /// Event name.
    pub event: String,
    /// Handler index in the module declaration order.
    pub handler: usize,
    /// Effective phase.
    pub phase: Phase,
    /// Instructions spent by this handler, including its guard.
    pub instructions: u32,
    /// `return` value, when present.
    pub result: Option<Value>,
}

/// Output of one deterministic tick.
#[derive(Clone, Debug, PartialEq)]
pub struct TickReport {
    /// Module id that owns the instance.
    pub module: String,
    /// Completed tick number (1-based).
    pub tick: u64,
    /// State after the tick.
    pub state: Option<String>,
    /// Transitions performed in this tick.
    pub transitions: Vec<Transition>,
    /// Commands to apply after commit.
    pub commands: Vec<Command>,
    /// Executed event handlers.
    pub handlers: Vec<HandlerReport>,
    /// Instruction evaluations spent in this tick.
    pub instructions: u32,
    /// Optional execution trace (`TickConfig::trace`).
    pub trace: Vec<TraceEvent>,
}

/// Accumulated cost for one event handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerCost {
    /// Handler index in the module.
    pub handler: usize,
    /// Event handled.
    pub event: String,
    /// Number of executions.
    pub calls: u64,
    /// Sum of instructions spent by the handler.
    pub total_instructions: u64,
    /// Largest instruction count observed in one execution.
    pub max_instructions: u32,
    /// Instruction count of the most recent execution.
    pub last_instructions: u32,
}

impl HandlerCost {
    /// Returns the average instructions per execution (`0.0` when never called).
    pub fn average_instructions(&self) -> f64 {
        if self.calls == 0 {
            0.0
        } else {
            self.total_instructions as f64 / self.calls as f64
        }
    }
}

/// Per-instance cost profile aggregated from [`TickReport::handlers`].
///
/// Only handlers that actually ran are counted; guard-false attempts are not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CostProfile {
    module: String,
    ticks: u64,
    total_instructions: u64,
    handlers: BTreeMap<usize, HandlerCost>,
}

impl CostProfile {
    /// Creates an empty profile for `module`.
    pub fn new(module: impl Into<String>) -> Self {
        Self {
            module: module.into(),
            ticks: 0,
            total_instructions: 0,
            handlers: BTreeMap::new(),
        }
    }

    /// Returns the module id.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// Returns the number of recorded ticks.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Returns total instructions across recorded ticks.
    pub fn total_instructions(&self) -> u64 {
        self.total_instructions
    }

    /// Returns per-handler costs in handler-index order.
    pub fn handlers(&self) -> impl Iterator<Item = &HandlerCost> {
        self.handlers.values()
    }

    /// Returns the cost for one handler index.
    pub fn handler(&self, handler: usize) -> Option<&HandlerCost> {
        self.handlers.get(&handler)
    }

    /// Records one successful tick.
    pub fn record(&mut self, report: &TickReport) {
        if report.module != self.module {
            return;
        }
        self.ticks = self.ticks.saturating_add(1);
        self.total_instructions = self
            .total_instructions
            .saturating_add(u64::from(report.instructions));

        for executed in &report.handlers {
            let cost = self
                .handlers
                .entry(executed.handler)
                .or_insert_with(|| HandlerCost {
                    handler: executed.handler,
                    event: executed.event.clone(),
                    calls: 0,
                    total_instructions: 0,
                    max_instructions: 0,
                    last_instructions: 0,
                });
            cost.event = executed.event.clone();
            cost.calls = cost.calls.saturating_add(1);
            cost.total_instructions = cost
                .total_instructions
                .saturating_add(u64::from(executed.instructions));
            cost.max_instructions = cost.max_instructions.max(executed.instructions);
            cost.last_instructions = executed.instructions;
        }
    }

    /// Clears counters but keeps the module id.
    pub fn reset(&mut self) {
        self.ticks = 0;
        self.total_instructions = 0;
        self.handlers.clear();
    }
}

/// Runtime failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    /// Host read/call failed.
    Host {
        /// Original host error.
        error: HostError,
        /// Source span associated with the call, when available.
        span: Option<Span>,
    },
    /// Type or evaluation error.
    Type {
        /// Failure reason.
        message: String,
        /// Source span.
        span: Span,
    },
    /// The per-tick instruction budget was exhausted.
    BudgetExceeded {
        /// Configured limit.
        limit: u32,
        /// Evaluations spent before the failure.
        spent: u32,
        /// Source span of the evaluation that hit the limit.
        span: Span,
    },
    /// The module is structurally inconsistent for execution.
    InvalidModule {
        /// Failure reason.
        message: String,
        /// Source span associated with the failure, when available.
        span: Option<Span>,
    },
}

impl RuntimeError {
    fn host(error: HostError, span: Span) -> Self {
        Self::Host {
            error,
            span: Some(span),
        }
    }

    fn type_error(span: Span, message: impl Into<String>) -> Self {
        Self::Type {
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Host { error, span } => match span {
                Some(span) => write!(formatter, "{}:{}: host: {error}", span.line, span.column),
                None => write!(formatter, "host: {error}"),
            },
            Self::Type { message, span } => {
                write!(formatter, "{}:{}: {message}", span.line, span.column)
            }
            Self::BudgetExceeded { limit, spent, span } => {
                write!(
                    formatter,
                    "{}:{}: orçamento de instruções excedido: limite={limit} gasto={spent}",
                    span.line, span.column
                )
            }
            Self::InvalidModule { message, span } => match span {
                Some(span) => write!(
                    formatter,
                    "{}:{}: módulo inválido: {message}",
                    span.line, span.column
                ),
                None => write!(formatter, "módulo inválido: {message}"),
            },
        }
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Host { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl From<HostError> for RuntimeError {
    fn from(error: HostError) -> Self {
        Self::Host { error, span: None }
    }
}

fn duration_to_ticks(duration: Duration, ticks_per_second: u32) -> u64 {
    let ticks_per_second = f64::from(ticks_per_second.max(1));
    let ticks = match duration.unit {
        DurationUnit::Ticks => f64::from(duration.value),
        DurationUnit::Seconds => f64::from(duration.value) * ticks_per_second,
        DurationUnit::Milliseconds => f64::from(duration.value) * ticks_per_second / 1_000.0,
    };
    if !ticks.is_finite() || ticks <= 0.0 {
        return 1;
    }
    ticks.ceil().max(1.0) as u64
}

fn initial_state_timers(state: &StateDecl, config: TickConfig, now: u64) -> Vec<TimerSlot> {
    state
        .items
        .iter()
        .map(|item| match item {
            StateItem::Every { every, .. } => TimerSlot::new(
                now.saturating_add(duration_to_ticks(*every, config.ticks_per_second)),
                true,
            ),
            StateItem::After { after, .. } => TimerSlot::new(
                now.saturating_add(duration_to_ticks(*after, config.ticks_per_second)),
                true,
            ),
            _ => TimerSlot::inactive(),
        })
        .collect()
}

fn initial_module_timers(module: &EblModule, config: TickConfig) -> Vec<TimerSlot> {
    module
        .timers
        .iter()
        .map(|timer| match (timer.every, timer.after) {
            (Some(every), _) => {
                TimerSlot::new(duration_to_ticks(every, config.ticks_per_second), true)
            }
            (_, Some(after)) => {
                TimerSlot::new(duration_to_ticks(after, config.ticks_per_second), true)
            }
            _ => TimerSlot::inactive(),
        })
        .collect()
}

fn timer_due(slots: &[TimerSlot], index: usize, now: u64) -> bool {
    slots
        .get(index)
        .is_some_and(|slot| slot.active && now >= slot.next_tick)
}

fn effective_phase(phase: Option<Phase>) -> Phase {
    phase.unwrap_or(Phase::Pre)
}

fn priority_value(priority: Option<&crate::ebl::Priority>) -> i32 {
    match priority {
        Some(crate::ebl::Priority::High) => 100,
        Some(crate::ebl::Priority::Normal) | None => 0,
        Some(crate::ebl::Priority::Low) => -100,
        Some(crate::ebl::Priority::Number(value)) => *value,
    }
}
