use std::time::Duration;

use bevy::prelude::*;
use bevy::time::{Time, TimeUpdateStrategy};
use entity_lang::parse_ebl;
use entity_lang::runtime::{
    CallArg, Command, CommandBuffer, CommandTarget, EntityId, Event, HostError, Value,
};
use entity_lang_bevy::{
    try_bevy_entity, BehaviorActionCatalog, BehaviorBridge, BehaviorCommand, BehaviorEffectHandler,
    BehaviorEffectPlugin, BehaviorEmit, BehaviorError, BehaviorEvent, BehaviorInstance,
    BehaviorPlugin, BehaviorSpawnError,
};

#[derive(Resource, Default)]
struct TestBridge {
    beat_count: u32,
    ready: bool,
    victim: Option<Entity>,
}

impl BehaviorBridge for TestBridge {
    fn get_member(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _receiver: &Value,
        member: &str,
    ) -> Result<Value, HostError> {
        if member == "ready" {
            Ok(Value::Bool(self.ready))
        } else {
            Ok(Value::Null)
        }
    }

    fn call_function(
        &mut self,
        world: &mut World,
        _entity: Entity,
        name: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        if name == "beat" {
            self.beat_count += 1;
        }
        if name == "explode" {
            return Err(HostError::new("boom"));
        }
        if name == "kill_other" {
            if let Some(victim) = self.victim.take() {
                world.despawn(victim);
            }
            return Ok(Value::Null);
        }
        if name == "emit_signal" {
            commands.emit(
                "signal",
                vec![CallArg {
                    name: None,
                    value: Value::Number(1.0),
                }],
            );
            return Ok(Value::Null);
        }
        commands.action(name, args.to_vec());
        Ok(Value::Null)
    }
}

#[derive(Component, Default)]
struct Counter(u32);

#[derive(Resource, Default)]
struct TestEffects {
    actions: Vec<String>,
    sets: usize,
    emits: Vec<String>,
}

impl BehaviorEffectHandler for TestEffects {
    fn action(&mut self, world: &mut World, entity: Entity, name: &str, _args: &[CallArg]) {
        self.actions.push(name.to_string());
        if name == "heal" {
            if let Some(mut counter) = world.get_mut::<Counter>(entity) {
                counter.0 += 1;
            }
        }
    }

    fn set(&mut self, world: &mut World, entity: Entity, target: &CommandTarget, value: &Value) {
        if target.members.len() == 1 && target.members[0] == "counter" {
            if let (Some(mut counter), Some(number)) =
                (world.get_mut::<Counter>(entity), value.as_number())
            {
                counter.0 = number as u32;
            }
            self.sets += 1;
        }
    }

    fn emit(&mut self, _world: &mut World, _entity: Entity, name: &str, _args: &[CallArg]) {
        self.emits.push(name.to_string());
    }
}

#[derive(Resource, Default)]
struct CommandLog(Vec<BehaviorCommand>);

#[derive(Resource, Default)]
struct ErrorLog(Vec<BehaviorError>);

#[derive(Resource, Default)]
struct EmitLog(Vec<BehaviorEmit>);

#[derive(Resource, Default)]
struct ChangedCount(usize);

fn collect_emits(mut reader: MessageReader<BehaviorEmit>, mut log: ResMut<EmitLog>) {
    log.0.extend(reader.read().cloned());
}

fn count_changed(query: Query<(), Changed<BehaviorInstance>>, mut count: ResMut<ChangedCount>) {
    count.0 += query.iter().count();
}

fn collect_commands(mut reader: MessageReader<BehaviorCommand>, mut log: ResMut<CommandLog>) {
    log.0.extend(reader.read().cloned());
}

fn collect_errors(mut reader: MessageReader<BehaviorError>, mut log: ResMut<ErrorLog>) {
    log.0.extend(reader.read().cloned());
}

fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(BehaviorPlugin::<TestBridge>::default())
        .add_plugins(BehaviorEffectPlugin::<TestEffects>::default())
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .init_resource::<CommandLog>()
        .init_resource::<ErrorLog>()
        .init_resource::<EmitLog>()
        .init_resource::<ChangedCount>()
        .add_systems(
            Last,
            (
                collect_commands,
                collect_errors,
                collect_emits,
                count_changed,
            ),
        );
    app.update();
    app
}

fn spawn_behavior(app: &mut App, source: &str) -> Entity {
    let module = parse_ebl(source).expect("EBL válido");
    let entity = app.world_mut().spawn_empty().id();
    let behavior = BehaviorInstance::spawn::<TestBridge>(app.world_mut(), entity, &module)
        .expect("behavior spawn");
    app.world_mut().entity_mut(entity).insert(behavior);
    entity
}

fn spawn_behavior_with_counter(app: &mut App, source: &str) -> Entity {
    let module = parse_ebl(source).expect("EBL válido");
    let entity = app.world_mut().spawn(Counter(0)).id();
    let behavior = BehaviorInstance::spawn::<TestBridge>(app.world_mut(), entity, &module)
        .expect("behavior spawn");
    app.world_mut().entity_mut(entity).insert(behavior);
    entity
}

fn catalog_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(BehaviorPlugin::<TestBridge>::default())
        .add_plugins(BehaviorEffectPlugin::<BehaviorActionCatalog>::default())
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    app.update();
    app
}

#[test]
fn spawn_without_bridge_returns_typed_error() {
    let mut app = test_app();
    let _ = app.world_mut().remove_resource::<TestBridge>();
    let module = parse_ebl("module m { }").expect("módulo válido");
    let entity = app.world_mut().spawn_empty().id();

    let result = BehaviorInstance::spawn::<TestBridge>(app.world_mut(), entity, &module);
    assert!(matches!(result, Err(BehaviorSpawnError::MissingBridge(_))));
    assert!(app.world().get_resource::<TestBridge>().is_none());
}

#[test]
fn ticks_behavior_and_emits_commands() {
    let mut app = test_app();
    let entity = spawn_behavior(&mut app, "module m { every 1 ticks { beat() } }");
    app.update();

    let log = &app.world().resource::<CommandLog>().0;
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].entity, entity);
    assert!(matches!(&log[0].command, Command::Action { name, .. } if name == "beat"));
    assert_eq!(app.world().resource::<TestBridge>().beat_count, 1);
    assert!(app.world().get::<BehaviorInstance>(entity).is_some());
}

#[test]
fn bridge_reads_members_and_events_emit_commands() {
    let mut app = test_app();
    app.world_mut().resource_mut::<TestBridge>().ready = true;
    let entity = spawn_behavior(
        &mut app,
        "module m { on ping() { if self.ready { hit() } } }",
    );
    app.world_mut()
        .get_mut::<BehaviorInstance>(entity)
        .expect("behavior")
        .send(Event::new("ping"));
    app.update();

    let log = &app.world().resource::<CommandLog>().0;
    assert!(log
        .iter()
        .any(|entry| matches!(&entry.command, Command::Action { name, .. } if name == "hit")));
}

#[test]
fn behavior_event_message_is_forwarded_to_instance() {
    let mut app = test_app();
    app.world_mut().resource_mut::<TestBridge>().ready = true;
    let entity = spawn_behavior(
        &mut app,
        "module m { on ping() { if self.ready { hit() } } }",
    );
    let _ = app
        .world_mut()
        .write_message(BehaviorEvent::new(entity, "ping"));
    app.update();

    let log = &app.world().resource::<CommandLog>().0;
    assert!(log
        .iter()
        .any(|entry| matches!(&entry.command, Command::Action { name, .. } if name == "hit")));
}

#[test]
fn ebl_emit_becomes_behavior_emit_message() {
    let mut app = test_app();
    let entity = spawn_behavior(&mut app, "module m { on ping() { emit_signal() } }");
    let _ = app
        .world_mut()
        .write_message(BehaviorEvent::new(entity, "ping"));
    app.update();

    let emits = &app.world().resource::<EmitLog>().0;
    assert_eq!(emits.len(), 1);
    assert_eq!(emits[0].entity, entity);
    assert_eq!(emits[0].name, "signal");
    assert_eq!(emits[0].args.len(), 1);
    assert_eq!(emits[0].args[0].value, Value::Number(1.0));
}

#[test]
fn tick_does_not_mark_component_changed() {
    let mut app = test_app();
    let _ = spawn_behavior(&mut app, "module m { every 1 ticks { beat() } }");
    app.update();
    assert!(
        app.world().resource::<ChangedCount>().0 > 0,
        "a inserção do componente deve marcar Changed"
    );

    app.world_mut().resource_mut::<ChangedCount>().0 = 0;
    app.update();
    assert_eq!(
        app.world().resource::<ChangedCount>().0,
        0,
        "o tick não deve marcar BehaviorInstance como changed"
    );
}

#[test]
fn bridge_can_despawn_other_behavior_without_panicking() {
    let mut app = test_app();
    let killer = spawn_behavior(&mut app, "module m { on kill() { kill_other() } }");
    let victim = spawn_behavior(&mut app, "module m { every 1 ticks { beat() } }");
    app.world_mut().resource_mut::<TestBridge>().victim = Some(victim);
    app.world_mut()
        .get_mut::<BehaviorInstance>(killer)
        .expect("behavior")
        .send(Event::new("kill"));
    app.update();

    assert!(app.world().get_entity(victim).is_err());
    assert!(app.world().get::<BehaviorInstance>(killer).is_some());
}

#[test]
fn behavior_event_is_forwarded_without_a_fixed_step() {
    let mut app = test_app();
    let entity = spawn_behavior(&mut app, "module m { on ping() { hit() } }");
    let _ = app
        .world_mut()
        .write_message(BehaviorEvent::new(entity, "ping"));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    app.update();

    let behavior = app
        .world()
        .get::<BehaviorInstance>(entity)
        .expect("behavior");
    assert_eq!(
        behavior.instance().expect("instance").queued_events().len(),
        1,
        "PreUpdate deve encaminhar mesmo sem passo fixo"
    );
}

#[test]
fn invalid_entity_bits_are_rejected() {
    assert!(try_bevy_entity(EntityId(0)).is_none());
}

#[test]
fn action_catalog_dispatches_registered_handlers() {
    let mut app = catalog_app();
    app.world_mut()
        .resource_mut::<BehaviorActionCatalog>()
        .register("heal", |world, entity, _args| {
            if let Some(mut counter) = world.get_mut::<Counter>(entity) {
                counter.0 += 1;
            }
        });
    let entity = spawn_behavior_with_counter(&mut app, "module m { every 1 ticks { heal() } }");
    app.update();

    assert_eq!(app.world().get::<Counter>(entity).expect("counter").0, 1);
}

#[test]
fn unknown_action_is_ignored() {
    let mut app = catalog_app();
    let entity = spawn_behavior_with_counter(&mut app, "module m { every 1 ticks { unknown() } }");
    app.update();

    assert_eq!(app.world().get::<Counter>(entity).expect("counter").0, 0);
    assert!(app.world().resource::<BehaviorActionCatalog>().is_empty());
}

#[test]
fn action_catalog_registers_removes_and_lists() {
    let mut app = catalog_app();
    {
        let mut catalog = app.world_mut().resource_mut::<BehaviorActionCatalog>();
        catalog
            .register("b", |_, _, _| {})
            .register("a", |_, _, _| {});
        assert!(catalog.contains("a"));
        assert_eq!(catalog.names().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(catalog.len(), 2);
        assert!(catalog.remove("a"));
        assert!(!catalog.contains("a"));
    }
    assert!(app
        .world()
        .resource::<BehaviorActionCatalog>()
        .contains("b"));
}

#[test]
fn action_effect_is_applied_to_game_world() {
    let mut app = test_app();
    let entity = spawn_behavior_with_counter(&mut app, "module m { every 1 ticks { heal() } }");
    app.update();

    assert_eq!(app.world().get::<Counter>(entity).expect("counter").0, 1);
    assert!(app
        .world()
        .resource::<TestEffects>()
        .actions
        .iter()
        .any(|name| name == "heal"));
}

#[test]
fn set_effect_is_applied_to_game_world() {
    let mut app = test_app();
    let entity =
        spawn_behavior_with_counter(&mut app, "module m { on set() { self.counter = 5 } }");
    let _ = app
        .world_mut()
        .get_mut::<BehaviorInstance>(entity)
        .expect("behavior")
        .send(Event::new("set"));
    app.update();

    assert_eq!(app.world().get::<Counter>(entity).expect("counter").0, 5);
    assert_eq!(app.world().resource::<TestEffects>().sets, 1);
}

#[test]
fn host_error_emits_behavior_error_and_keeps_component() {
    let mut app = test_app();
    let entity = spawn_behavior(&mut app, "module m { on go() { explode() } }");
    app.world_mut()
        .get_mut::<BehaviorInstance>(entity)
        .expect("behavior")
        .send(Event::new("go"));
    app.update();

    let errors = &app.world().resource::<ErrorLog>().0;
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].entity, entity);
    assert!(app.world().get::<BehaviorInstance>(entity).is_some());

    let commands = &app.world().resource::<CommandLog>().0;
    assert!(commands.is_empty());
}
