//! Registry that maps resolved ESL fields to game ECS components.
//!
//! [`ComponentBinding`] is implemented by the game to write one field into its
//! own components. [`ComponentBindingRegistry`] stores bindings by field name;
//! [`apply_component_bindings`] runs after [`crate::EslResolveSet`] and applies
//! `EslResolved` values to entities that changed.

use std::collections::BTreeMap;

use bevy::prelude::*;
use entity_lang::EslValue;

use crate::EslResolved;

/// System set that applies [`ComponentBinding`]s in `Update`.
///
/// Game systems that read the resulting components should run after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EslApplySet;

/// Writes one resolved ESL field into game components.
///
/// Bindings are keyed by field name in [`ComponentBindingRegistry`]. If a field
/// appears in both domains, `apply_stat` runs before `apply_visual` for that
/// field (ordering is per field, not global).
///
/// While a binding runs, [`ComponentBindingRegistry`] is temporarily removed
/// from the `World`; read registry state through the binding itself.
pub trait ComponentBinding: Send + Sync + 'static {
    /// Applies a value from the `stats` domain.
    fn apply_stat(&mut self, _world: &mut World, _entity: Entity, _value: f32) {}

    /// Applies a value from the `visual` domain.
    fn apply_visual(&mut self, _world: &mut World, _entity: Entity, _value: &EslValue) {}
}

/// Registry of field-name → [`ComponentBinding`].
///
/// The registry is deterministic (`BTreeMap`) and bumps its revision whenever a
/// binding is registered or removed, forcing entities to be re-applied.
#[derive(Resource, Default)]
pub struct ComponentBindingRegistry {
    bindings: BTreeMap<String, Box<dyn ComponentBinding>>,
    revision: u64,
}

impl ComponentBindingRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers or replaces the binding for `field`.
    pub fn register<B>(&mut self, field: impl Into<String>, binding: B) -> &mut Self
    where
        B: ComponentBinding,
    {
        self.bindings.insert(field.into(), Box::new(binding));
        self.revision = self.revision.wrapping_add(1);
        self
    }

    /// Removes the binding for `field`, returning whether it existed.
    pub fn remove(&mut self, field: &str) -> bool {
        let removed = self.bindings.remove(field).is_some();
        if removed {
            self.revision = self.revision.wrapping_add(1);
        }
        removed
    }

    /// Returns whether a binding exists for `field`.
    pub fn contains(&self, field: &str) -> bool {
        self.bindings.contains_key(field)
    }

    /// Returns the number of registered fields.
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Returns whether no binding is registered.
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    /// Iterates over registered field names in sorted order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.bindings.keys().map(String::as_str)
    }

    /// Monotonic revision used to invalidate previously applied results.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Bumps the revision, forcing all entities to be re-applied.
    ///
    /// Use this after mutating a binding through interior mutability.
    pub fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn get_mut(&mut self, field: &str) -> Option<&mut Box<dyn ComponentBinding>> {
        self.bindings.get_mut(field)
    }
}

#[derive(Component)]
struct EslApplied {
    revision: u64,
    resolved: EslResolved,
}

/// Applies resolved fields to entities through [`ComponentBindingRegistry`].
///
/// Values that stop matching are not reset automatically; implement a reset in
/// the game or re-register the binding when needed. A binding may despawn the
/// entity, which stops the remaining fields for that entity.
pub(crate) fn apply_component_bindings(world: &mut World) {
    // Markers for entities whose EslResolved is gone must not suppress a future
    // re-application.
    let mut stale = Vec::new();
    {
        let mut query = world.query_filtered::<Entity, (With<EslApplied>, Without<EslResolved>)>();
        stale.extend(query.iter(world));
    }
    for entity in stale {
        world.entity_mut(entity).remove::<EslApplied>();
    }

    let Some(mut registry) = world.remove_resource::<ComponentBindingRegistry>() else {
        return;
    };
    if registry.is_empty() {
        world.insert_resource(registry);
        return;
    }

    let revision = registry.revision();
    let fields = registry.names().map(str::to_string).collect::<Vec<_>>();
    let mut work = Vec::new();
    {
        let mut query = world.query::<(Entity, &EslResolved, Option<&EslApplied>)>();
        for (entity, resolved, applied) in query.iter(world) {
            if applied.is_some_and(|applied| {
                applied.revision == revision && applied.resolved == *resolved
            }) {
                continue;
            }
            work.push((entity, resolved.clone()));
        }
    }

    for (entity, resolved) in work {
        if world.get_entity(entity).is_err() {
            continue;
        }
        for field in &fields {
            let Some(binding) = registry.get_mut(field) else {
                continue;
            };
            if world.get_entity(entity).is_err() {
                break;
            }
            if let Some(value) = resolved.stats.get(field) {
                binding.apply_stat(world, entity, *value);
            }
            if world.get_entity(entity).is_err() {
                break;
            }
            if let Some(value) = resolved.visuals.get(field) {
                binding.apply_visual(world, entity, value);
            }
        }
        if world.get_entity(entity).is_ok() {
            world
                .entity_mut(entity)
                .insert(EslApplied { revision, resolved });
        }
    }

    world.insert_resource(registry);
}
