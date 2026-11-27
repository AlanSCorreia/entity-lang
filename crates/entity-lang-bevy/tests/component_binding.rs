use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang::{parse_esl, EslValue};
use entity_lang_bevy::{
    ComponentBinding, ComponentBindingRegistry, EntityLanguagePlugin, EslAsset, EslBinding,
};

#[derive(Component, Debug, PartialEq)]
struct Speed(f32);

#[derive(Component, Debug, PartialEq)]
struct Tint(String);

struct CombatBinding;

impl ComponentBinding for CombatBinding {
    fn apply_stat(&mut self, world: &mut World, entity: Entity, value: f32) {
        world.entity_mut(entity).insert(Speed(value));
    }

    fn apply_visual(&mut self, world: &mut World, entity: Entity, value: &EslValue) {
        if let Some(text) = value.as_str() {
            world.entity_mut(entity).insert(Tint(text.to_string()));
        }
    }
}

fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .add_plugins(EntityLanguagePlugin);
    app
}

fn add_stylesheet(app: &mut App, source: &str) -> Handle<EslAsset> {
    let stylesheet = parse_esl(source).expect("ESL válido");
    app.world_mut()
        .resource_mut::<Assets<EslAsset>>()
        .add(EslAsset { stylesheet })
}

#[test]
fn registry_tracks_fields_and_revision() {
    let mut registry = ComponentBindingRegistry::new();
    assert!(registry.is_empty());
    let initial = registry.revision();

    registry.register("speed", CombatBinding);
    assert!(registry.contains("speed"));
    assert_eq!(registry.len(), 1);
    assert_eq!(registry.names().collect::<Vec<_>>(), ["speed"]);
    assert!(registry.revision() > initial);

    let after_register = registry.revision();
    registry.invalidate();
    assert!(registry.revision() > after_register);

    let after_invalidate = registry.revision();
    assert!(registry.remove("speed"));
    assert!(registry.is_empty());
    assert!(registry.revision() > after_invalidate);
    assert!(!registry.remove("speed"));
}

struct DespawnBinding;

impl ComponentBinding for DespawnBinding {
    fn apply_stat(&mut self, world: &mut World, entity: Entity, _value: f32) {
        world.despawn(entity);
    }
}

struct CountingAfterDespawn(Arc<AtomicUsize>);

impl ComponentBinding for CountingAfterDespawn {
    fn apply_stat(&mut self, _world: &mut World, _entity: Entity, _value: f32) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn despawn_during_apply_stops_remaining_fields() {
    let mut app = test_app();
    let calls = Arc::new(AtomicUsize::new(0));
    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("aaa", DespawnBinding)
        .register("zzz", CountingAfterDespawn(calls.clone()));
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.hero { aaa: 1; zzz: 2; }\n",
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();

    assert!(app.world().get_entity(entity).is_err());
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "campos seguintes não recebem entidade morta"
    );
}

#[test]
fn applies_stats_and_visuals_to_game_components() {
    let mut app = test_app();
    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("speed", CombatBinding)
        .register("tint", CombatBinding);

    let handle = add_stylesheet(
        &mut app,
        r##"
@version 2;
@domain stats;
.hero { speed: 5; }
@domain visual;
.hero { tint: "#ffcc00"; }
"##,
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();

    assert_eq!(app.world().get::<Speed>(entity), Some(&Speed(5.0)));
    assert_eq!(
        app.world().get::<Tint>(entity),
        Some(&Tint("#ffcc00".to_string()))
    );
}

#[test]
fn re_applies_when_resolved_values_change() {
    let mut app = test_app();
    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("speed", CombatBinding);

    let handle = add_stylesheet(
        &mut app,
        r#"
@version 2;
@domain stats;
.hero { speed: 5; }
.hero.buffed { speed: 8; }
"#,
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();
    assert_eq!(app.world().get::<Speed>(entity), Some(&Speed(5.0)));

    app.world_mut()
        .get_mut::<EslBinding>(entity)
        .expect("binding")
        .subject
        .classes
        .insert("buffed".to_string());
    app.update();
    assert_eq!(app.world().get::<Speed>(entity), Some(&Speed(8.0)));
}

struct OffsetBinding(f32);

impl ComponentBinding for OffsetBinding {
    fn apply_stat(&mut self, world: &mut World, entity: Entity, value: f32) {
        world.entity_mut(entity).insert(Speed(value + self.0));
    }
}

#[test]
fn re_registration_forces_re_application() {
    let mut app = test_app();
    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("speed", OffsetBinding(0.0));
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.hero { speed: 5; }\n",
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();
    assert_eq!(app.world().get::<Speed>(entity), Some(&Speed(5.0)));

    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("speed", OffsetBinding(10.0));
    app.update();
    assert_eq!(
        app.world().get::<Speed>(entity),
        Some(&Speed(15.0)),
        "revisão do registry invalida EslApplied"
    );
}

struct CountingBinding(Arc<AtomicUsize>);

impl ComponentBinding for CountingBinding {
    fn apply_stat(&mut self, world: &mut World, entity: Entity, value: f32) {
        self.0.fetch_add(1, Ordering::SeqCst);
        world.entity_mut(entity).insert(Speed(value));
    }
}

#[test]
fn does_not_reapply_unchanged_results() {
    let mut app = test_app();
    let calls = Arc::new(AtomicUsize::new(0));
    app.world_mut()
        .resource_mut::<ComponentBindingRegistry>()
        .register("speed", CountingBinding(calls.clone()));
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.hero { speed: 5; }\n",
    );
    app.world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"));
    app.update();
    app.update();

    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
