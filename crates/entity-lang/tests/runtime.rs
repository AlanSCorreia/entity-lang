use std::collections::BTreeMap;

use entity_lang::ebl::Phase;
use entity_lang::parse_ebl;
use entity_lang::runtime::{
    BehaviorHost, CallArg, Command, CommandBuffer, EntityId, Event, HostError, Instance, Runtime,
    RuntimeError, TickConfig, TimerKind, TraceEvent, Transition, TransitionReason, Value,
};

const BANDIT: &str = r#"
module bandit {
  memory {
    last_seen: Position?
    alert: u8 = 0
  }

  sense sight(range: 20.0 blocks, fov: 120deg)
  sense hearing(range: 10.0 blocks)

  state patrol (default) {
    when sight.sees(player) -> combat
    every 1.0s { wander(around: spawn, radius: 12.0 blocks) }
  }

  state combat {
    on enter { last_seen = player.position }
    when target? and target.distance <= self.weapon_reach {
      attack(target)
    } else when target? {
      chase(target, speed: 1.15 blocks/s)
    }
    after 5.0s when not sight.sees(player) -> search
  }

  state search {
    on enter { if last_seen? { move_to(last_seen) } }
    after 8.0s -> patrol
  }
}
"#;

#[derive(Default)]
struct TestHost {
    sight: bool,
    target: Option<EntityId>,
    items: Vec<Value>,
    transaction_ok: bool,
    deny_actions: bool,
    member_reads: Vec<String>,
}

impl BehaviorHost for TestHost {
    fn resolve(&mut self, _entity: EntityId, name: &str) -> Result<Value, HostError> {
        match name {
            "player" => Ok(Value::Entity(EntityId(1))),
            "target" => Ok(self.target.map_or(Value::Null, Value::Entity)),
            "spawn" => Ok(Value::Entity(EntityId(0))),
            _ => Ok(Value::Null),
        }
    }

    fn get_member(
        &mut self,
        _entity: EntityId,
        receiver: &Value,
        member: &str,
    ) -> Result<Value, HostError> {
        self.member_reads.push(member.to_string());
        match (receiver, member) {
            (Value::Entity(id), "position") => Ok(Value::String(format!("pos:{}", id.0))),
            (Value::Entity(id), "distance") => {
                Ok(Value::Number(if *id == EntityId(2) { 1.5 } else { 99.0 }))
            }
            (Value::Entity(_), "weapon_reach") => Ok(Value::Number(2.0)),
            (Value::Entity(_), "ok") => Ok(Value::Bool(self.transaction_ok)),
            _ => Ok(Value::Null),
        }
    }

    fn call_function(
        &mut self,
        _entity: EntityId,
        name: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        match name {
            "find" => Ok(self.target.map_or(Value::Null, Value::Entity)),
            "items" => Ok(Value::List(self.items.clone())),
            "fail" => Err(HostError::new("ação recusada pelo host")),
            _ => {
                if self.deny_actions {
                    return Err(HostError::new("ações desativadas"));
                }
                commands.action(name, args.to_vec());
                Ok(Value::Null)
            }
        }
    }

    fn call_method(
        &mut self,
        _entity: EntityId,
        receiver: &Value,
        method: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        match (receiver, method) {
            (Value::Entity(_), "has") => Ok(Value::Bool(true)),
            _ => {
                commands.action(method, args.to_vec());
                Ok(Value::Null)
            }
        }
    }

    fn call_sense(
        &mut self,
        _entity: EntityId,
        sense: &entity_lang::ebl::SenseDecl,
        method: &str,
        _args: &[CallArg],
    ) -> Result<Value, HostError> {
        match (sense.name.as_str(), method) {
            ("sight", "sees") => Ok(Value::Bool(self.sight)),
            _ => Ok(Value::Null),
        }
    }
}

#[derive(Debug, PartialEq)]
struct Trace {
    tick: u64,
    state: Option<String>,
    transitions: Vec<Transition>,
    commands: Vec<Command>,
    memory: BTreeMap<String, Value>,
}

fn tick(runtime: &Runtime, instance: &mut Instance, host: &mut TestHost) -> Trace {
    let report = runtime.tick(instance, host).expect("tick válido");
    Trace {
        tick: report.tick,
        state: report.state,
        transitions: report.transitions,
        commands: report.commands,
        memory: instance.memory().clone(),
    }
}

fn action_names(commands: &[Command]) -> Vec<String> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Action { name, .. } => Some(name.clone()),
            Command::Set { .. } | Command::Emit { .. } => None,
        })
        .collect()
}

fn test_runtime(ticks_per_second: u32, instruction_budget: u32) -> Runtime {
    Runtime::new(TickConfig {
        ticks_per_second,
        instruction_budget,
        trace: false,
    })
}

fn run_bandit() -> Vec<Trace> {
    let module = parse_ebl(BANDIT).expect("bandit válido");
    let runtime = test_runtime(10, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(10), &mut host)
        .expect("spawn");
    let mut trace = Vec::with_capacity(141);
    for tick_index in 1..=141 {
        if tick_index == 11 {
            host.sight = true;
        }
        if tick_index == 13 {
            host.target = Some(EntityId(2));
        }
        if tick_index == 14 {
            host.sight = false;
        }
        trace.push(tick(&runtime, &mut instance, &mut host));
    }
    trace
}

#[test]
fn bandit_vertical_slice_and_replay_are_deterministic() {
    let trace = run_bandit();

    assert_eq!(trace[9].tick, 10);
    assert_eq!(action_names(&trace[9].commands), ["wander"]);
    assert_eq!(trace[9].state.as_deref(), Some("patrol"));

    assert_eq!(trace[10].tick, 11);
    assert_eq!(trace[10].state.as_deref(), Some("combat"));
    assert_eq!(
        trace[10].transitions,
        [Transition {
            from: "patrol".to_string(),
            to: "combat".to_string(),
        }]
    );
    assert_eq!(
        trace[10].memory.get("last_seen"),
        Some(&Value::String("pos:1".to_string()))
    );

    assert_eq!(trace[11].tick, 12);
    assert!(trace[11].commands.is_empty());

    assert_eq!(trace[12].tick, 13);
    assert_eq!(action_names(&trace[12].commands), ["attack"]);

    assert_eq!(trace[60].tick, 61);
    assert_eq!(trace[60].state.as_deref(), Some("search"));
    assert_eq!(
        trace[60].transitions,
        [Transition {
            from: "combat".to_string(),
            to: "search".to_string(),
        }]
    );
    assert_eq!(action_names(&trace[60].commands), ["attack", "move_to"]);

    assert_eq!(trace[140].tick, 141);
    assert_eq!(trace[140].state.as_deref(), Some("patrol"));
    assert_eq!(
        trace[140].transitions,
        [Transition {
            from: "search".to_string(),
            to: "patrol".to_string(),
        }]
    );

    assert_eq!(trace, run_bandit(), "replay deve ser byte a byte estável");
}

#[test]
fn events_use_phase_priority_and_typed_results() {
    let source = r#"
module events {
  on ping() priority: low phase: pre { low() }
  on ping() priority: high phase: pre { high() }
  on ping() { default_pre() }
  on ping() phase: post { post() }

  on calc(x: Number) -> Number {
    return x * 2
  }
}
"#;
    let module = parse_ebl(source).expect("eventos válidos");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    instance.send(Event::new("ping"));
    let report = runtime.tick(&mut instance, &mut host).expect("tick");
    assert_eq!(
        action_names(&report.commands),
        ["high", "default_pre", "low", "post"]
    );
    assert_eq!(
        report
            .handlers
            .iter()
            .map(|handler| handler.handler)
            .collect::<Vec<_>>(),
        [1, 2, 0, 3]
    );
    assert_eq!(report.handlers[0].phase, Phase::Pre);
    assert_eq!(report.handlers[3].phase, Phase::Post);

    instance.send(Event::new("calc").with_arg(5.0));
    let report = runtime.tick(&mut instance, &mut host).expect("tick");
    assert_eq!(report.handlers.len(), 1);
    assert_eq!(report.handlers[0].result, Some(Value::Number(10.0)));
}

#[test]
fn state_timers_are_cancelled_when_state_changes() {
    let source = r#"
module timers {
  state a (default) {
    after 5 ticks -> b
    every 2 ticks { tick_a() }
  }

  state b {
    after 5 ticks -> a
    every 2 ticks { tick_b() }
  }
}
"#;
    let module = parse_ebl(source).expect("timers válidos");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    let mut actions = Vec::new();
    let mut transitions = Vec::new();
    for _ in 0..12 {
        let report = runtime.tick(&mut instance, &mut host).expect("tick");
        actions.push(action_names(&report.commands));
        transitions.push(report.transitions);
    }

    assert_eq!(actions[0], Vec::<String>::new());
    assert_eq!(actions[1], ["tick_a"]);
    assert_eq!(actions[2], Vec::<String>::new());
    assert_eq!(actions[3], ["tick_a"]);
    assert_eq!(actions[4], Vec::<String>::new());
    assert_eq!(
        transitions[4],
        [Transition {
            from: "a".to_string(),
            to: "b".to_string(),
        }]
    );
    assert_eq!(actions[5], Vec::<String>::new());
    assert_eq!(actions[6], ["tick_b"]);
    assert_eq!(actions[8], ["tick_b"]);
    assert_eq!(actions[9], Vec::<String>::new());
    assert_eq!(
        transitions[9],
        [Transition {
            from: "b".to_string(),
            to: "a".to_string(),
        }]
    );
    assert_eq!(actions[11], ["tick_a"]);
}

#[test]
fn transactions_commit_rollback_and_nest() {
    let source = r#"
module tx {
  memory {
    value: u8 = 0
  }

  on commit() {
    transaction {
      value = 7
      ok()
    }
  }

  on rollback() {
    transaction {
      value = 9
      fail()
    } else {
      fallback()
    }
  }

  on nested() {
    transaction {
      value = 1
      transaction {
        value = 2
        fail()
      } else {
        inner_fallback()
      }
      value = 3
    }
  }

  on guard_false() {
    transaction when self.ok {
      value = 99
    } else {
      guard_fallback()
    }
  }
}
"#;
    let module = parse_ebl(source).expect("transações válidas");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    instance.send(Event::new("commit"));
    let report = runtime.tick(&mut instance, &mut host).expect("commit");
    assert_eq!(action_names(&report.commands), ["ok"]);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(7.0)));

    instance.send(Event::new("rollback"));
    let report = runtime.tick(&mut instance, &mut host).expect("rollback");
    assert_eq!(action_names(&report.commands), ["fallback"]);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(7.0)));

    instance.send(Event::new("nested"));
    let report = runtime.tick(&mut instance, &mut host).expect("nested");
    assert_eq!(action_names(&report.commands), ["inner_fallback"]);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(3.0)));

    instance.send(Event::new("guard_false"));
    let report = runtime.tick(&mut instance, &mut host).expect("guard false");
    assert_eq!(action_names(&report.commands), ["guard_fallback"]);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(3.0)));

    host.transaction_ok = true;
    instance.send(Event::new("guard_false"));
    let report = runtime.tick(&mut instance, &mut host).expect("guard true");
    assert!(report.commands.is_empty());
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(99.0)));
}

#[test]
fn budget_exceeded_restores_the_tick() {
    let source = r#"
module budget {
  on do() {
    a()
    b()
    c()
  }
}
"#;
    let module = parse_ebl(source).expect("módulo válido");
    let runtime = test_runtime(60, 2);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    instance.send(Event::new("do"));
    let error = runtime
        .tick(&mut instance, &mut host)
        .expect_err("orçamento deve estourar");
    match error {
        RuntimeError::BudgetExceeded { span, .. } => {
            assert_eq!(span.line, 4);
            assert_eq!(span.column, 5);
        }
        other => panic!("erro inesperado: {other:?}"),
    }
    assert_eq!(instance.tick(), 0);
    assert_eq!(instance.queued_events().len(), 1);

    let unlimited = test_runtime(60, 0);
    let report = unlimited.tick(&mut instance, &mut host).expect("tick");
    assert_eq!(action_names(&report.commands), ["a", "b", "c"]);
    assert_eq!(instance.tick(), 1);
}

#[test]
fn memory_defaults_for_loops_and_let_else() {
    let source = r#"
module memory {
  memory {
    total: u8 = 0
    last: Position?
  }

  on scan() {
    for item in items() {
      total = total + item
    }
  }

  on missing() {
    let target = find() else { return }
    target.position = spawn
  }
}
"#;
    let module = parse_ebl(source).expect("memória válida");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost {
        items: vec![Value::Number(1.0), Value::Number(2.0), Value::Number(3.0)],
        ..TestHost::default()
    };
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    assert_eq!(instance.memory().get("last"), Some(&Value::Null));
    assert_eq!(instance.memory().get("total"), Some(&Value::Number(0.0)));

    instance.send(Event::new("scan"));
    let report = runtime.tick(&mut instance, &mut host).expect("scan");
    assert!(report.commands.is_empty());
    assert_eq!(instance.memory().get("total"), Some(&Value::Number(6.0)));

    instance.send(Event::new("missing"));
    let report = runtime.tick(&mut instance, &mut host).expect("missing");
    assert!(report.commands.is_empty());
    assert_eq!(instance.memory().get("total"), Some(&Value::Number(6.0)));

    host.target = Some(EntityId(2));
    instance.send(Event::new("missing"));
    let report = runtime.tick(&mut instance, &mut host).expect("missing hit");
    assert_eq!(report.commands.len(), 1);
    match &report.commands[0] {
        Command::Set { target, value } => {
            assert_eq!(target.root, Value::Entity(EntityId(2)));
            assert_eq!(target.members, ["position"]);
            assert_eq!(*value, Value::Entity(EntityId(0)));
        }
        other => panic!("comando inesperado: {other:?}"),
    }
}

#[test]
fn trace_records_module_handlers_states_and_timers() {
    let source = r#"
module trace {
  on ping() { hit() }

  state idle (default) {
    after 2 ticks -> done
  }

  state done {
  }
}
"#;
    let module = parse_ebl(source).expect("módulo válido");
    let runtime = Runtime::new(TickConfig {
        ticks_per_second: 60,
        instruction_budget: 0,
        trace: true,
    });
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    instance.send(Event::new("ping"));
    let report = runtime.tick(&mut instance, &mut host).expect("tick 1");
    assert_eq!(report.module, "trace");
    assert_eq!(report.handlers.len(), 1);
    assert!(report.handlers[0].instructions > 0);
    assert!(report.trace.iter().any(|event| matches!(
        event,
        TraceEvent::StateEnter { state } if state == "idle"
    )));
    assert!(report.trace.iter().any(|event| matches!(
        event,
        TraceEvent::HandlerStart {
            handler: 0,
            phase: entity_lang::ebl::Phase::Pre,
            ..
        }
    )));
    assert!(report
        .trace
        .iter()
        .any(|event| matches!(event, TraceEvent::HandlerEnd { handler: 0, .. })));

    let report = runtime.tick(&mut instance, &mut host).expect("tick 2");
    assert_eq!(
        report.trace,
        [
            TraceEvent::TimerFired {
                kind: TimerKind::StateAfter,
                index: 0,
            },
            TraceEvent::StateExit {
                state: "idle".to_string(),
            },
            TraceEvent::Transition {
                from: "idle".to_string(),
                to: "done".to_string(),
                reason: TransitionReason::After,
            },
            TraceEvent::StateEnter {
                state: "done".to_string(),
            },
        ]
    );
}

#[test]
fn trace_disabled_matches_enabled_execution() {
    let source = r#"
module parity {
  on ping() { hit() }

  state a (default) {
    after 2 ticks -> b
  }

  state b {
  }
}
"#;
    let module = parse_ebl(source).expect("módulo válido");
    let traced = Runtime::new(TickConfig {
        ticks_per_second: 60,
        instruction_budget: 0,
        trace: true,
    });
    let untraced = Runtime::new(TickConfig {
        ticks_per_second: 60,
        instruction_budget: 0,
        trace: false,
    });
    let mut traced_host = TestHost::default();
    let mut untraced_host = TestHost::default();
    let mut traced_instance = traced
        .spawn(&module, EntityId(1), &mut traced_host)
        .expect("spawn traced");
    let mut untraced_instance = untraced
        .spawn(&module, EntityId(1), &mut untraced_host)
        .expect("spawn untraced");

    let mut saw_trace = false;
    for _ in 0..3 {
        traced_instance.send(Event::new("ping"));
        untraced_instance.send(Event::new("ping"));
        let traced_report = traced
            .tick(&mut traced_instance, &mut traced_host)
            .expect("traced tick");
        let untraced_report = untraced
            .tick(&mut untraced_instance, &mut untraced_host)
            .expect("untraced tick");

        assert_eq!(traced_report.module, untraced_report.module);
        assert_eq!(traced_report.tick, untraced_report.tick);
        assert_eq!(traced_report.state, untraced_report.state);
        assert_eq!(traced_report.transitions, untraced_report.transitions);
        assert_eq!(traced_report.commands, untraced_report.commands);
        assert_eq!(traced_report.handlers, untraced_report.handlers);
        assert_eq!(traced_report.instructions, untraced_report.instructions);
        assert!(untraced_report.trace.is_empty());
        saw_trace |= !traced_report.trace.is_empty();
    }
    assert!(saw_trace);
}

#[test]
fn profile_aggregates_cost_per_handler_and_ignores_failed_ticks() {
    let source = r#"
module profile {
  on ping() { ok() }
  on other() { ok() }
  on guarded() when false { ok() }
  on fail() { fail() }
}
"#;
    let module = parse_ebl(source).expect("módulo válido");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");
    instance.enable_profiling();

    for event in ["ping", "ping", "other"] {
        instance.send(Event::new(event));
        runtime.tick(&mut instance, &mut host).expect("tick");
    }

    let profile = instance.profile().expect("perfil");
    assert_eq!(profile.module(), "profile");
    assert_eq!(profile.ticks(), 3);
    assert!(profile.total_instructions() > 0);

    let ping = profile.handler(0).expect("handler ping");
    assert_eq!(ping.event, "ping");
    assert_eq!(ping.calls, 2);
    assert!(ping.total_instructions > 0);
    assert!(ping.max_instructions > 0);
    assert!(ping.last_instructions > 0);
    assert!(ping.average_instructions() > 0.0);

    let other = profile.handler(1).expect("handler other");
    assert_eq!(other.calls, 1);
    assert!(profile.handler(2).is_none());

    instance.send(Event::new("guarded"));
    runtime
        .tick(&mut instance, &mut host)
        .expect("guarded tick");
    assert_eq!(instance.profile().expect("perfil").ticks(), 4);
    assert!(instance.profile().expect("perfil").handler(2).is_none());

    instance.send(Event::new("fail"));
    assert!(runtime.tick(&mut instance, &mut host).is_err());
    assert_eq!(
        instance.profile().expect("perfil").ticks(),
        4,
        "tick com erro não pode entrar no perfil"
    );

    instance.reset_profile();
    let profile = instance.profile().expect("perfil");
    assert_eq!(profile.ticks(), 0);
    assert_eq!(profile.total_instructions(), 0);
    assert_eq!(profile.handlers().count(), 0);

    let taken = instance.take_profile().expect("perfil retirado");
    assert_eq!(taken.module(), "profile");
    assert!(instance.profile().is_none());

    instance.enable_profiling();
    assert_eq!(instance.profile().expect("perfil novo").ticks(), 0);
    instance.disable_profiling();
    assert!(instance.profile().is_none());
}

#[test]
fn memory_can_be_persisted_and_restored() {
    let source = "module persist { memory { value: u8 = 1 } }";
    let module = parse_ebl(source).expect("módulo válido");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    let saved = instance.memory().clone();
    let mut changed = saved.clone();
    changed.insert("value".to_string(), Value::Number(42.0));
    instance.restore_memory(changed);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(42.0)));

    instance.restore_memory(saved);
    assert_eq!(instance.memory().get("value"), Some(&Value::Number(1.0)));
}

#[test]
fn on_enter_exit_order_and_module_timers() {
    let source = r#"
module order {
  every 2 ticks { beat() }
  after 3 ticks { done() }

  state a (default) {
    on exit { exit_a() }
    when true -> b
  }

  state b {
    on enter { enter_b() }
  }
}
"#;
    let module = parse_ebl(source).expect("ordem válida");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    let mut actions = Vec::new();
    let mut transitions = Vec::new();
    for _ in 0..6 {
        let report = runtime.tick(&mut instance, &mut host).expect("tick");
        actions.push(action_names(&report.commands));
        transitions.push(report.transitions);
    }

    assert_eq!(actions[0], ["exit_a", "enter_b"]);
    assert_eq!(
        transitions[0],
        [Transition {
            from: "a".to_string(),
            to: "b".to_string(),
        }]
    );
    assert_eq!(actions[1], ["beat"]);
    assert_eq!(actions[2], ["done"]);
    assert_eq!(actions[3], ["beat"]);
    assert_eq!(actions[4], Vec::<String>::new());
    assert_eq!(actions[5], ["beat"]);
}

#[test]
fn optional_chain_short_circuits_without_member_reads() {
    let source = r#"
module opt {
  on check() {
    if target? and target.distance <= 2.0 {
      hit()
    } else {
      miss()
    }
  }
}
"#;
    let module = parse_ebl(source).expect("opcional válido");
    let runtime = test_runtime(60, 0);
    let mut host = TestHost::default();
    let mut instance = runtime
        .spawn(&module, EntityId(1), &mut host)
        .expect("spawn");

    instance.send(Event::new("check"));
    let report = runtime.tick(&mut instance, &mut host).expect("tick");
    assert_eq!(action_names(&report.commands), ["miss"]);
    assert!(
        !host.member_reads.iter().any(|member| member == "distance"),
        "target? deve curto-circuitar a leitura de distance"
    );
}
