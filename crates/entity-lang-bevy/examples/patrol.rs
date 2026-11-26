//! Headless patrol/combat demo for the Bevy adapter.
//!
//! Run with:
//! `cargo run -p entity-lang-bevy --example patrol`
//!
//! The adapter's Bevy features do not include a window/renderer. This example
//! exercises the ECS runtime, bridge, effect handler and action catalog in a
//! deterministic fixed-tick simulation.

use bevy::prelude::*;
use bevy::time::{Time, TimeUpdateStrategy};
use entity_lang::ebl::SenseDecl;
use entity_lang::parse_ebl;
use entity_lang::runtime::{CallArg, CommandBuffer, HostError, Value};
use entity_lang_bevy::{
    entity_id, try_bevy_entity, BehaviorActionCatalog, BehaviorBridge, BehaviorEffectPlugin,
    BehaviorInstance, BehaviorPlugin, BehaviorTickSet,
};

const TICKS: u64 = 1_200;

#[derive(Component)]
struct Player;

#[derive(Component)]
struct Bandit;

#[derive(Component)]
struct Position(f32);

#[derive(Component)]
struct Health(f32);

#[derive(Resource)]
struct PatrolBridge {
    player: Entity,
    bandit: Entity,
    sight_range: f32,
    spawn_x: f32,
}

impl Default for PatrolBridge {
    fn default() -> Self {
        Self {
            player: Entity::PLACEHOLDER,
            bandit: Entity::PLACEHOLDER,
            sight_range: 12.0,
            spawn_x: 0.0,
        }
    }
}

impl PatrolBridge {
    fn distance(&self, world: &World) -> f32 {
        let bandit = world
            .get::<Position>(self.bandit)
            .map(|position| position.0)
            .unwrap_or(0.0);
        let player = world
            .get::<Position>(self.player)
            .map(|position| position.0)
            .unwrap_or(0.0);
        (bandit - player).abs()
    }
}

impl BehaviorBridge for PatrolBridge {
    fn resolve(
        &mut self,
        world: &mut World,
        _entity: Entity,
        name: &str,
    ) -> Result<Value, HostError> {
        match name {
            "player" => Ok(Value::Entity(entity_id(self.player))),
            "target" => {
                if self.distance(world) <= self.sight_range {
                    Ok(Value::Entity(entity_id(self.player)))
                } else {
                    Ok(Value::Null)
                }
            }
            "spawn" => Ok(Value::Number(self.spawn_x)),
            _ => Ok(Value::Null),
        }
    }

    fn get_member(
        &mut self,
        world: &mut World,
        entity: Entity,
        receiver: &Value,
        member: &str,
    ) -> Result<Value, HostError> {
        match member {
            "position" => {
                let target = receiver
                    .as_entity()
                    .and_then(try_bevy_entity)
                    .unwrap_or(entity);
                let x = world
                    .get::<Position>(target)
                    .map(|position| position.0)
                    .unwrap_or(0.0);
                Ok(Value::Number(x))
            }
            "distance" => {
                let target = receiver
                    .as_entity()
                    .and_then(try_bevy_entity)
                    .unwrap_or(self.player);
                let owner_x = world
                    .get::<Position>(entity)
                    .map(|position| position.0)
                    .unwrap_or(0.0);
                let target_x = world
                    .get::<Position>(target)
                    .map(|position| position.0)
                    .unwrap_or(0.0);
                Ok(Value::Number((owner_x - target_x).abs()))
            }
            "weapon_reach" => Ok(Value::Number(2.0)),
            _ => Ok(Value::Null),
        }
    }

    fn call_function(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        name: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        commands.action(name, args.to_vec());
        Ok(Value::Null)
    }

    fn call_sense(
        &mut self,
        world: &mut World,
        _entity: Entity,
        sense: &SenseDecl,
        method: &str,
        _args: &[CallArg],
    ) -> Result<Value, HostError> {
        if sense.name == "sight" && method == "sees" {
            Ok(Value::Bool(self.distance(world) <= self.sight_range))
        } else {
            Ok(Value::Null)
        }
    }
}

#[derive(Resource, Default)]
struct DemoClock {
    tick: u64,
}

#[derive(Resource, Default)]
struct LastState(Option<String>);

#[derive(Resource, Default)]
struct DemoLog {
    chase: u32,
    attack: u32,
}

fn setup(world: &mut World) {
    let module = parse_ebl(include_str!("../assets/bandit.ebl")).expect("bandit.ebl válido");
    let player = world.spawn((Player, Position(50.0), Health(1_000.0))).id();
    let bandit = world.spawn((Bandit, Position(0.0), Health(100.0))).id();
    world.insert_resource(PatrolBridge {
        player,
        bandit,
        sight_range: 12.0,
        spawn_x: 0.0,
    });
    let behavior =
        BehaviorInstance::spawn::<PatrolBridge>(world, bandit, &module).expect("behavior spawn");
    world.entity_mut(bandit).insert(behavior);

    let mut catalog = world.resource_mut::<BehaviorActionCatalog>();
    catalog.register("wander", |world, entity, _args| {
        if let Some(mut position) = world.get_mut::<Position>(entity) {
            position.0 = (position.0 + 1.0).clamp(0.0, 24.0);
        }
        println!("  wander -> x={:.1}", position_of(world, entity));
    });
    catalog.register("chase", |world, entity, args| {
        let speed = named_number(args, "speed").unwrap_or(1.0);
        let target = args
            .first()
            .and_then(|arg| arg.value.as_entity())
            .and_then(try_bevy_entity);
        let target_x = target
            .and_then(|target| world.get::<Position>(target))
            .map(|position| position.0);
        if let Some(target_x) = target_x {
            if let Some(mut position) = world.get_mut::<Position>(entity) {
                position.0 += (target_x - position.0).signum() * speed;
            }
        }
        let x = position_of(world, entity);
        let chases = {
            let mut log = world.resource_mut::<DemoLog>();
            log.chase += 1;
            log.chase
        };
        if chases.is_multiple_of(16) {
            println!("  chase -> x={x:.1}");
        }
    });
    catalog.register("attack", move |world, _entity, _args| {
        if let Some(mut health) = world.get_mut::<Health>(player) {
            health.0 -= 1.0;
        }
        let attacks = {
            let mut log = world.resource_mut::<DemoLog>();
            log.attack += 1;
            log.attack
        };
        if attacks.is_multiple_of(32) {
            let hp = world
                .get::<Health>(player)
                .map(|health| health.0)
                .unwrap_or(0.0);
            println!("  attack -> player hp={hp:.0}");
        }
    });
    catalog.register("move_to", |world, entity, args| {
        if let Some(value) = args.first().and_then(|arg| arg.value.as_number()) {
            if let Some(mut position) = world.get_mut::<Position>(entity) {
                position.0 = value;
            }
        }
        println!("  move_to -> x={:.1}", position_of(world, entity));
    });
}

fn position_of(world: &World, entity: Entity) -> f32 {
    world
        .get::<Position>(entity)
        .map(|position| position.0)
        .unwrap_or(0.0)
}

fn named_number(args: &[CallArg], name: &str) -> Option<f32> {
    args.iter()
        .find(|arg| arg.name.as_deref() == Some(name))
        .and_then(|arg| arg.value.as_number())
}

fn drive_demo(mut clock: ResMut<DemoClock>, mut player: Query<&mut Position, With<Player>>) {
    clock.tick += 1;
    match clock.tick {
        100 => {
            for mut position in &mut player {
                position.0 = 10.0;
            }
            println!("player se aproxima (x=10)");
        }
        500 => {
            for mut position in &mut player {
                position.0 = 50.0;
            }
            println!("player foge (x=50)");
        }
        _ => {}
    }
}

fn report_state(behavior: Query<&BehaviorInstance, With<Bandit>>, mut last: ResMut<LastState>) {
    for behavior in &behavior {
        let state = behavior.state().map(str::to_string);
        if state != last.0 {
            println!("  estado -> {}", state.as_deref().unwrap_or("<nenhum>"));
            last.0 = state;
        }
    }
}

fn report_status(
    clock: Res<DemoClock>,
    health: Query<&Health, With<Player>>,
    position: Query<&Position, With<Bandit>>,
) {
    if clock.tick > 0 && clock.tick.is_multiple_of(128) {
        let hp = health.iter().next().map(|health| health.0).unwrap_or(0.0);
        let x = position
            .iter()
            .next()
            .map(|position| position.0)
            .unwrap_or(0.0);
        println!("t={:4} hp={hp:4.0} bandit_x={x:5.1}", clock.tick);
    }
}

fn main() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(BehaviorPlugin::<PatrolBridge>::default())
        .add_plugins(BehaviorEffectPlugin::<BehaviorActionCatalog>::default())
        .insert_resource(Time::<Fixed>::from_hz(64.0))
        .insert_resource(TimeUpdateStrategy::FixedTimesteps(1))
        .init_resource::<DemoClock>()
        .init_resource::<LastState>()
        .init_resource::<DemoLog>()
        .add_systems(Startup, setup)
        .add_systems(FixedUpdate, drive_demo.before(BehaviorTickSet))
        .add_systems(Update, (report_state, report_status));

    println!("entity-lang patrol demo (headless, 64 Hz)");
    for _ in 0..TICKS {
        app.update();
    }

    let bandit = app.world().resource::<PatrolBridge>().bandit;
    if let Some(behavior) = app.world().get::<BehaviorInstance>(bandit) {
        println!("estado final: {:?}", behavior.state());
        println!("memória final: {:?}", behavior.memory());
    }
}
