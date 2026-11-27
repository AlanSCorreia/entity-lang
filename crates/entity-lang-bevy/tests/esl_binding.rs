use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang::{parse_esl, EslValue};
use entity_lang_bevy::{EntityLanguagePlugin, EslAsset, EslBinding, EslResolved};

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
fn resolves_bindings_with_hierarchy_and_custom_properties() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        r##"
@version 2;
@domain stats;
entity > .hero { speed: 5; health: calc(var(--base) * 2); }
@domain visual;
.hero { --base: 4; --accent: "#ffcc00"; tint: var(--accent); }
"##,
    );

    let parent = app
        .world_mut()
        .spawn(EslBinding::new(handle.clone()).with_class("container"))
        .id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(parent),
            EslBinding::new(handle).with_class("hero").with_id("core:x"),
        ))
        .id();
    app.update();

    let resolved = app
        .world()
        .get::<EslResolved>(child)
        .expect("binding resolvido");
    assert!(resolved.errors.is_empty(), "{:?}", resolved.errors);
    assert_eq!(resolved.stats["speed"], 5.0);
    assert_eq!(resolved.stats["health"], 8.0);
    assert_eq!(
        resolved.visuals["tint"],
        EslValue::String("#ffcc00".to_string())
    );
    assert_eq!(resolved.custom_properties["--base"], EslValue::Number(4.0));
}

#[test]
fn re_resolves_when_binding_changes() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        r#"
@version 2;
@domain stats;
.hero:not(.dead) { speed: 5; }
"#,
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();
    assert_eq!(
        app.world()
            .get::<EslResolved>(entity)
            .expect("resolvido")
            .stats["speed"],
        5.0
    );

    app.world_mut()
        .get_mut::<EslBinding>(entity)
        .expect("binding")
        .subject
        .classes
        .insert("dead".to_string());
    app.update();
    let resolved = app.world().get::<EslResolved>(entity).expect("resolvido");
    assert!(
        !resolved.stats.contains_key("speed"),
        "regra deixa de casar após mudar a classe"
    );
}

#[test]
fn re_resolves_when_the_stylesheet_is_modified() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.hero { speed: 5; }\n",
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle.clone()).with_class("hero"))
        .id();
    app.update();
    assert_eq!(
        app.world()
            .get::<EslResolved>(entity)
            .expect("resolvido")
            .stats["speed"],
        5.0
    );

    let replacement = parse_esl("@version 2;\n@domain stats;\n.hero { speed: 7; }\n").expect("ESL");
    {
        let mut assets = app.world_mut().resource_mut::<Assets<EslAsset>>();
        let mut asset = assets.get_mut(&handle).expect("asset");
        asset.stylesheet = replacement;
    }
    app.update();
    assert_eq!(
        app.world()
            .get::<EslResolved>(entity)
            .expect("resolvido")
            .stats["speed"],
        7.0
    );
}

#[test]
fn re_resolves_when_reparented_or_ancestor_binding_changes() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.container > .hero { speed: 5; }\n",
    );
    let container = app
        .world_mut()
        .spawn(EslBinding::new(handle.clone()).with_class("container"))
        .id();
    let other = app.world_mut().spawn(EslBinding::new(handle.clone())).id();
    let child = app
        .world_mut()
        .spawn((
            ChildOf(container),
            EslBinding::new(handle).with_class("hero"),
        ))
        .id();
    app.update();
    let speed = app
        .world()
        .get::<EslResolved>(child)
        .expect("resolvido")
        .stats
        .get("speed")
        .copied();
    assert_eq!(speed, Some(5.0));

    app.world_mut().entity_mut(child).insert(ChildOf(other));
    app.update();
    assert!(
        !app.world()
            .get::<EslResolved>(child)
            .expect("resolvido")
            .stats
            .contains_key("speed"),
        "reparentar invalida o contexto"
    );

    app.world_mut().entity_mut(child).insert(ChildOf(container));
    app.update();
    assert_eq!(
        app.world()
            .get::<EslResolved>(child)
            .expect("resolvido")
            .stats["speed"],
        5.0
    );

    app.world_mut()
        .get_mut::<EslBinding>(container)
        .expect("binding")
        .subject
        .classes
        .remove("container");
    app.update();
    assert!(
        !app.world()
            .get::<EslResolved>(child)
            .expect("resolvido")
            .stats
            .contains_key("speed"),
        "mudar o binding do ancestral invalida o descendente"
    );
}

#[test]
fn unbound_ancestors_are_gaps_for_the_child_combinator() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        r#"
@version 2;
@domain stats;
entity > .hero { speed: 5; }
entity .hero { health: 10; }
"#,
    );
    let grandparent = app.world_mut().spawn(EslBinding::new(handle.clone())).id();
    let middle = app.world_mut().spawn(ChildOf(grandparent)).id();
    let child = app
        .world_mut()
        .spawn((ChildOf(middle), EslBinding::new(handle).with_class("hero")))
        .id();
    app.update();

    let resolved = app
        .world()
        .get::<EslResolved>(child)
        .expect("binding resolvido");
    assert!(
        !resolved.stats.contains_key("speed"),
        "o pai real não tem binding, então `>` não pode casar o avô"
    );
    assert_eq!(
        resolved.stats["health"], 10.0,
        "descendente atravessa o gap"
    );
}

#[test]
fn removing_the_binding_clears_the_resolved_component() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain stats;\n.hero { speed: 5; }\n",
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle).with_class("hero"))
        .id();
    app.update();
    assert!(app.world().get::<EslResolved>(entity).is_some());

    app.world_mut().entity_mut(entity).remove::<EslBinding>();
    app.update();
    assert!(
        app.world().get::<EslResolved>(entity).is_none(),
        "remover o binding limpa o resultado"
    );
}

#[test]
fn reports_evaluation_errors_and_clears_on_asset_removal() {
    let mut app = test_app();
    let handle = add_stylesheet(
        &mut app,
        "@version 2;\n@domain visual;\n.hero { tint: var(--missing); }\n",
    );
    let entity = app
        .world_mut()
        .spawn(EslBinding::new(handle.clone()).with_class("hero"))
        .id();
    app.update();

    let resolved = app.world().get::<EslResolved>(entity).expect("resolvido");
    assert!(resolved.errors.iter().any(|error| error.property == "tint"));
    assert!(!resolved.visuals.contains_key("tint"));

    app.world_mut()
        .resource_mut::<Assets<EslAsset>>()
        .remove(&handle);
    // Asset events are emitted at the end of the asset maintenance schedule;
    // the resolver observes them on the next update.
    app.update();
    app.update();
    assert!(
        app.world().get::<EslResolved>(entity).is_none(),
        "asset removido limpa o resultado"
    );
}
