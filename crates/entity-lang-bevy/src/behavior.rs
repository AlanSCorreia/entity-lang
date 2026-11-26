//! Bevy integration for the EBL runtime.
//!
//! [`BehaviorInstance`] is a component that owns one `entity_lang` runtime
//! instance. [`BehaviorPlugin`] ticks all instances in `FixedUpdate` and emits
//! [`BehaviorCommand`] messages for the game.
//!
//! The game implements [`BehaviorBridge`] to read its own components/resources
//! and to turn EBL calls into commands or direct world mutations.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use bevy::ecs::message::{MessageCursor, Messages};
use bevy::prelude::*;
use entity_lang::ebl::{EblModule, SenseDecl};
use entity_lang::runtime::{
    BehaviorHost, CallArg, Command, CommandBuffer, CommandTarget, EntityId, Event, HostError,
    Instance, Runtime, RuntimeError, TickConfig, Value,
};

/// Error returned by [`BehaviorInstance::spawn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BehaviorSpawnError {
    /// The bridge resource is not present in the world.
    ///
    /// This happens, for example, when spawning from inside the bridge during a
    /// tick; the bridge is temporarily removed from the world.
    MissingBridge(&'static str),
    /// The core runtime rejected the module or its memory defaults.
    Runtime(RuntimeError),
}

impl std::fmt::Display for BehaviorSpawnError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingBridge(name) => {
                write!(formatter, "BehaviorBridge não registrado: {name}")
            }
            Self::Runtime(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for BehaviorSpawnError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingBridge(_) => None,
            Self::Runtime(error) => Some(error),
        }
    }
}

impl From<RuntimeError> for BehaviorSpawnError {
    fn from(error: RuntimeError) -> Self {
        Self::Runtime(error)
    }
}

/// Component that owns one EBL runtime instance.
///
/// The instance is `None` only while the tick system is running it; external
/// systems always observe `Some` between ticks.
#[derive(Component, Debug)]
pub struct BehaviorInstance {
    /// Core runtime instance.
    pub instance: Option<Instance>,
}

impl BehaviorInstance {
    /// Creates an instance for `entity` using the module and the bridge `B`.
    ///
    /// The bridge must be the same type registered by [`BehaviorPlugin`]. The
    /// spawn evaluates memory defaults; emitted commands are discarded.
    ///
    /// Returns [`BehaviorSpawnError::MissingBridge`] when `B` is not in the
    /// world. This happens if spawn is called from inside the bridge during a
    /// tick, because the bridge is temporarily removed. The function never
    /// fabricates a default bridge.
    pub fn spawn<B: BehaviorBridge>(
        world: &mut World,
        entity: Entity,
        module: &EblModule,
    ) -> Result<Self, BehaviorSpawnError> {
        let runtime = world
            .get_resource::<BehaviorRuntime>()
            .cloned()
            .unwrap_or_default()
            .runtime;
        let Some(mut bridge) = world.remove_resource::<B>() else {
            return Err(BehaviorSpawnError::MissingBridge(std::any::type_name::<B>()));
        };
        let result = {
            let mut host = BevyBehaviorHost {
                world,
                bridge: &mut bridge,
                entity,
            };
            runtime.spawn(module, entity_id(entity), &mut host)
        };
        world.insert_resource(bridge);
        result
            .map(|instance| Self {
                instance: Some(instance),
            })
            .map_err(BehaviorSpawnError::Runtime)
    }

    /// Returns the core instance, when present.
    pub fn instance(&self) -> Option<&Instance> {
        self.instance.as_ref()
    }

    /// Returns the core instance mutably, when present.
    pub fn instance_mut(&mut self) -> Option<&mut Instance> {
        self.instance.as_mut()
    }

    /// Returns the current state name.
    pub fn state(&self) -> Option<&str> {
        self.instance.as_ref().and_then(Instance::state)
    }

    /// Returns the committed memory.
    pub fn memory(&self) -> Option<&BTreeMap<String, Value>> {
        self.instance.as_ref().map(Instance::memory)
    }

    /// Queues an event for the next tick.
    ///
    /// Returns `false` when called while the tick system has temporarily taken
    /// the instance.
    pub fn send(&mut self, event: Event) -> bool {
        if let Some(instance) = &mut self.instance {
            instance.send(event);
            true
        } else {
            false
        }
    }
}

/// Runtime configuration resource used by [`BehaviorInstance::spawn`] and the
/// tick system.
///
/// The default assumes 64 Hz, matching Bevy's default `FixedUpdate` rate. Change
/// it if the game configures another fixed rate.
#[derive(Resource, Clone, Debug)]
pub struct BehaviorRuntime {
    /// Core runtime.
    pub runtime: Runtime,
}

impl Default for BehaviorRuntime {
    fn default() -> Self {
        Self {
            runtime: Runtime::new(TickConfig {
                ticks_per_second: 64,
                ..TickConfig::default()
            }),
        }
    }
}

/// System set containing the EBL tick system.
///
/// Order game systems that read [`BehaviorCommand`] after this set, or read
/// them in `Update`/`Last`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BehaviorTickSet;

/// System set that forwards [`BehaviorEvent`] messages in `PreUpdate`.
///
/// Game systems that write `BehaviorEvent` in `PreUpdate` should run before
/// this set. Messages written in `Update` are forwarded in the next frame's
/// `PreUpdate`, before the fixed tick, so they are not lost on frames without a
/// fixed step. Messages written in `FixedUpdate` are forwarded on the next
/// frame; use [`BehaviorInstance::send`] directly for same-step delivery.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BehaviorEventSet;

/// System set that applies [`BehaviorCommand`] effects in `Update`.
///
/// Order game systems after this set to observe mutations made by the effect
/// handler.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BehaviorCommandSet;

/// Game-side bridge between Bevy and EBL.
///
/// The bridge is temporarily removed from the world during the tick, so its
/// methods can freely read or mutate `world`. Prefer pushing [`Command`] values
/// into the [`CommandBuffer`] for effects that must respect transactions;
/// direct world mutations bypass EBL rollback.
///
/// While the bridge runs, the owner's [`BehaviorInstance::instance`] is
/// temporarily `None`. Use the `entity`/`world` parameters directly instead of
/// reading the component.
pub trait BehaviorBridge: Resource + Default {
    /// Resolves a free identifier such as `player` or `target`.
    fn resolve(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _name: &str,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Reads a member from an evaluated receiver.
    fn get_member(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _receiver: &Value,
        _member: &str,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a function or action.
    fn call_function(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _name: &str,
        _args: &[CallArg],
        _commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a method on a receiver.
    fn call_method(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _receiver: &Value,
        _method: &str,
        _args: &[CallArg],
        _commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }

    /// Calls a declared sense.
    fn call_sense(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _sense: &SenseDecl,
        _method: &str,
        _args: &[CallArg],
    ) -> Result<Value, HostError> {
        Ok(Value::Null)
    }
}

/// Bridge that returns `Null` for reads and emits no actions.
#[derive(Resource, Default, Debug)]
pub struct NoopBehaviorBridge;

impl BehaviorBridge for NoopBehaviorBridge {}

/// Applies EBL effects to the Bevy world.
///
/// The handler runs in an exclusive system, so methods receive `&mut World` and
/// can query/mutate components immediately. Implement only the effects the game
/// cares about; the defaults are no-ops.
pub trait BehaviorEffectHandler: Resource + Default {
    /// Applies a `Command::Action`.
    fn action(&mut self, _world: &mut World, _entity: Entity, _name: &str, _args: &[CallArg]) {}

    /// Applies a `Command::Set`.
    fn set(
        &mut self,
        _world: &mut World,
        _entity: Entity,
        _target: &CommandTarget,
        _value: &Value,
    ) {
    }

    /// Applies a `Command::Emit`.
    fn emit(&mut self, _world: &mut World, _entity: Entity, _name: &str, _args: &[CallArg]) {}
}

/// Effect handler that ignores every command.
#[derive(Resource, Default, Debug)]
pub struct NoopEffectHandler;

impl BehaviorEffectHandler for NoopEffectHandler {}

/// Registry of action names to game handlers.
///
/// The registry is deterministic (`BTreeMap`). It implements
/// [`BehaviorEffectHandler`] for actions only; `Set`/`Emit` are no-ops. For
/// custom `Set`/`Emit`, embed a catalog in your own handler.
#[derive(Resource, Default)]
pub struct BehaviorActionCatalog {
    actions: BTreeMap<String, ActionHandler>,
}

type ActionHandler = Box<dyn FnMut(&mut World, Entity, &[CallArg]) + Send + Sync>;

impl BehaviorActionCatalog {
    /// Registers or replaces an action handler.
    pub fn register<F>(&mut self, name: impl Into<String>, handler: F) -> &mut Self
    where
        F: FnMut(&mut World, Entity, &[CallArg]) + Send + Sync + 'static,
    {
        self.actions.insert(name.into(), Box::new(handler));
        self
    }

    /// Removes an action handler, returning whether it existed.
    pub fn remove(&mut self, name: &str) -> bool {
        self.actions.remove(name).is_some()
    }

    /// Returns whether an action name is registered.
    pub fn contains(&self, name: &str) -> bool {
        self.actions.contains_key(name)
    }

    /// Returns the number of registered actions.
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    /// Returns whether no action is registered.
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }

    /// Iterates over registered names in deterministic order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.actions.keys().map(String::as_str)
    }

    /// Dispatches an action. Returns `false` when the name is unknown.
    pub fn dispatch(
        &mut self,
        world: &mut World,
        entity: Entity,
        name: &str,
        args: &[CallArg],
    ) -> bool {
        let Some(handler) = self.actions.get_mut(name) else {
            return false;
        };
        handler(world, entity, args);
        true
    }
}

impl BehaviorEffectHandler for BehaviorActionCatalog {
    fn action(&mut self, world: &mut World, entity: Entity, name: &str, args: &[CallArg]) {
        let _ = self.dispatch(world, entity, name, args);
    }
}

/// Message emitted for every EBL command produced by a tick.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct BehaviorCommand {
    /// Entity that owns the behavior.
    pub entity: Entity,
    /// Tick that produced the command.
    pub tick: u64,
    /// Deferred command.
    pub command: Command,
}

/// Message emitted when a behavior tick fails.
///
/// The core runtime restores the instance before this message is emitted, so the
/// component remains usable for the next tick.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct BehaviorError {
    /// Entity that owns the behavior.
    pub entity: Entity,
    /// Failure returned by the core runtime.
    pub error: RuntimeError,
}

/// Bevy message that queues an EBL event on a behavior entity.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct BehaviorEvent {
    /// Target behavior entity.
    pub entity: Entity,
    /// EBL event.
    pub event: Event,
}

impl BehaviorEvent {
    /// Creates an event without arguments.
    pub fn new(entity: Entity, name: impl Into<String>) -> Self {
        Self {
            entity,
            event: Event::new(name),
        }
    }

    /// Adds a positional argument.
    #[must_use]
    pub fn with_arg(mut self, value: impl Into<Value>) -> Self {
        self.event = self.event.with_arg(value);
        self
    }
}

/// Bevy message emitted when EBL produces a `Command::Emit`.
///
/// The original command also remains available in [`BehaviorCommand`].
#[derive(Message, Clone, Debug, PartialEq)]
pub struct BehaviorEmit {
    /// Entity that owns the behavior.
    pub entity: Entity,
    /// Tick that produced the emission.
    pub tick: u64,
    /// Event name chosen by the bridge/EBL.
    pub name: String,
    /// Named/positional arguments.
    pub args: Vec<CallArg>,
}

/// Adds the EBL tick system and its messages/resources.
///
/// `B` must be the same bridge type used by [`BehaviorInstance::spawn`].
/// The game must add a time plugin (`MinimalPlugins` or `DefaultPlugins`) before
/// this plugin.
pub struct BehaviorPlugin<B: BehaviorBridge = NoopBehaviorBridge> {
    _marker: PhantomData<B>,
}

impl<B: BehaviorBridge> Default for BehaviorPlugin<B> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<B: BehaviorBridge> Plugin for BehaviorPlugin<B> {
    fn build(&self, app: &mut App) {
        app.init_resource::<B>()
            .init_resource::<BehaviorRuntime>()
            .add_message::<BehaviorCommand>()
            .add_message::<BehaviorError>()
            .add_message::<BehaviorEvent>()
            .add_message::<BehaviorEmit>()
            .add_systems(PreUpdate, forward_behavior_events.in_set(BehaviorEventSet))
            .add_systems(FixedUpdate, tick_behaviors::<B>.in_set(BehaviorTickSet));
    }
}

/// Applies [`BehaviorCommand`] messages through a [`BehaviorEffectHandler`].
///
/// Add this after [`BehaviorPlugin`]; it runs in `Update` so commands produced
/// by the fixed tick are already available.
pub struct BehaviorEffectPlugin<H: BehaviorEffectHandler = NoopEffectHandler> {
    _marker: PhantomData<H>,
}

impl<H: BehaviorEffectHandler> Default for BehaviorEffectPlugin<H> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<H: BehaviorEffectHandler> Plugin for BehaviorEffectPlugin<H> {
    fn build(&self, app: &mut App) {
        app.init_resource::<H>().add_systems(
            Update,
            dispatch_behavior_commands::<H>.in_set(BehaviorCommandSet),
        );
    }
}

/// Converts a Bevy entity into the stable id used by the EBL runtime.
pub fn entity_id(entity: Entity) -> EntityId {
    EntityId(entity.to_bits())
}

/// Converts an EBL entity id back into a Bevy entity.
///
/// Returns `None` when the bits do not encode a valid entity. The result may
/// still be stale; validate it with `World::get_entity` before use.
pub fn try_bevy_entity(id: EntityId) -> Option<Entity> {
    Entity::try_from_bits(id.0)
}

struct BevyBehaviorHost<'w, 'b, B: BehaviorBridge> {
    world: &'w mut World,
    bridge: &'b mut B,
    entity: Entity,
}

impl<B: BehaviorBridge> BehaviorHost for BevyBehaviorHost<'_, '_, B> {
    fn resolve(&mut self, _entity: EntityId, name: &str) -> Result<Value, HostError> {
        self.bridge.resolve(self.world, self.entity, name)
    }

    fn get_member(
        &mut self,
        _entity: EntityId,
        receiver: &Value,
        member: &str,
    ) -> Result<Value, HostError> {
        self.bridge
            .get_member(self.world, self.entity, receiver, member)
    }

    fn call_function(
        &mut self,
        _entity: EntityId,
        name: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        self.bridge
            .call_function(self.world, self.entity, name, args, commands)
    }

    fn call_method(
        &mut self,
        _entity: EntityId,
        receiver: &Value,
        method: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        self.bridge
            .call_method(self.world, self.entity, receiver, method, args, commands)
    }

    fn call_sense(
        &mut self,
        _entity: EntityId,
        sense: &SenseDecl,
        method: &str,
        args: &[CallArg],
    ) -> Result<Value, HostError> {
        self.bridge
            .call_sense(self.world, self.entity, sense, method, args)
    }
}

fn forward_behavior_events(
    mut events: MessageReader<BehaviorEvent>,
    mut behaviors: Query<&mut BehaviorInstance>,
) {
    for event in events.read() {
        if let Ok(mut behavior) = behaviors.get_mut(event.entity) {
            let _ = behavior.send(event.event.clone());
        }
    }
}

fn dispatch_behavior_commands<H: BehaviorEffectHandler>(
    mut cursor: Local<MessageCursor<BehaviorCommand>>,
    world: &mut World,
) {
    let Some(mut handler) = world.remove_resource::<H>() else {
        return;
    };
    let commands: Vec<BehaviorCommand> = {
        let Some(messages) = world.get_resource::<Messages<BehaviorCommand>>() else {
            world.insert_resource(handler);
            return;
        };
        cursor.read(messages).cloned().collect()
    };

    for message in commands {
        match message.command {
            Command::Action { name, args } => {
                handler.action(world, message.entity, &name, &args);
            }
            Command::Set { target, value } => {
                handler.set(world, message.entity, &target, &value);
            }
            Command::Emit { name, args } => {
                handler.emit(world, message.entity, &name, &args);
            }
        }
    }

    world.insert_resource(handler);
}

fn tick_behaviors<B: BehaviorBridge>(world: &mut World) {
    let Some(mut bridge) = world.remove_resource::<B>() else {
        return;
    };
    let runtime = world
        .get_resource::<BehaviorRuntime>()
        .cloned()
        .unwrap_or_default()
        .runtime;
    let entities: Vec<Entity> = world
        .query_filtered::<Entity, With<BehaviorInstance>>()
        .iter(world)
        .collect();

    for entity in entities {
        let mut instance = {
            let Some(mut behavior) = world.get_mut::<BehaviorInstance>(entity) else {
                continue;
            };
            let Some(instance) = behavior.bypass_change_detection().instance.take() else {
                continue;
            };
            instance
        };

        let result = {
            let mut host = BevyBehaviorHost {
                world,
                bridge: &mut bridge,
                entity,
            };
            runtime.tick(&mut instance, &mut host)
        };
        match result {
            Ok(report) => {
                for command in report.commands {
                    if let Command::Emit { name, args } = &command {
                        let _ = world.write_message(BehaviorEmit {
                            entity,
                            tick: report.tick,
                            name: name.clone(),
                            args: args.clone(),
                        });
                    }
                    let _ = world.write_message(BehaviorCommand {
                        entity,
                        tick: report.tick,
                        command,
                    });
                }
            }
            Err(error) => {
                let _ = world.write_message(BehaviorError { entity, error });
            }
        }

        if let Some(mut behavior) = world.get_mut::<BehaviorInstance>(entity) {
            let behavior = behavior.bypass_change_detection();
            if behavior.instance.is_none() {
                behavior.instance = Some(instance);
            }
        }
    }

    world.insert_resource(bridge);
}
