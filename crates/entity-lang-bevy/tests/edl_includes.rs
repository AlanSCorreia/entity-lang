use bevy::asset::{AssetPlugin, LoadState};
use bevy::prelude::*;
use entity_lang::{IncludeError, IncludeResolver};
use entity_lang_bevy::{AssetIncludeResolver, EdlAsset, EntityLanguagePlugin};

fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin {
        file_path: format!("{}/tests/assets", env!("CARGO_MANIFEST_DIR")),
        ..default()
    });
    app.add_plugins(EntityLanguagePlugin);
    app
}

fn load_edl(app: &mut App, path: &str) -> (Handle<EdlAsset>, LoadState) {
    let handle = app
        .world()
        .resource::<AssetServer>()
        .load::<EdlAsset>(path.to_owned());
    let mut state = LoadState::NotLoaded;
    for _ in 0..10_000 {
        app.update();
        state = app
            .world()
            .resource::<AssetServer>()
            .load_state(handle.id());
        if !matches!(state, LoadState::NotLoaded | LoadState::Loading) {
            return (handle, state);
        }
        std::thread::yield_now();
    }
    panic!("asset '{path}' não terminou de carregar (último estado: {state:?})");
}

fn failure_message(state: LoadState) -> String {
    let LoadState::Failed(error) = state else {
        panic!("esperava falha no carregamento");
    };
    error.to_string()
}

#[test]
fn loader_expands_nested_includes_relative_to_each_file() {
    let mut app = test_app();
    let (handle, state) = load_edl(&mut app, "includes/root.edl");
    assert!(matches!(state, LoadState::Loaded), "asset não carregou");

    let edl = app.world().resource::<Assets<EdlAsset>>();
    let document = &edl.get(&handle).expect("EdlAsset carregado").document;

    assert!(document.includes.is_empty());
    assert_eq!(document.requires, ["shared"]);
    assert_eq!(document.meta[0].value.as_deref(), Some("Base"));

    let guard = document.entity("base:guard").expect("include base");
    assert_eq!(
        guard.component("health").expect("health").attributes["max"],
        "100"
    );
    assert!(document.entity("extra:scout").is_some(), "include aninhado");
    assert!(
        document.entity("helpers:beacon").is_some(),
        "include resolvido relativo ao arquivo aninhado"
    );

    let elite = document.entity("core:elite").expect("extends local");
    assert_eq!(elite.classes, ["actor", "elite"]);
    let health = elite.component("health").expect("health herdado");
    assert_eq!(health.attributes["max"], "100");
    assert_eq!(health.attributes["current"], "80");
}

#[test]
fn loader_without_includes_keeps_working() {
    let mut app = test_app();
    let (handle, state) = load_edl(&mut app, "includes/base.edl");
    assert!(matches!(state, LoadState::Loaded), "asset não carregou");

    let edl = app.world().resource::<Assets<EdlAsset>>();
    let document = &edl.get(&handle).expect("EdlAsset carregado").document;
    assert_eq!(document.prefabs().count(), 1);
    assert!(document.entity("base:guard").is_some());
}

#[test]
fn loader_reports_missing_includes_with_context() {
    let mut app = test_app();
    let (_, state) = load_edl(&mut app, "includes/missing.edl");

    let message = failure_message(state);
    assert!(message.contains("include não encontrado"), "{message}");
    assert!(message.contains("does_not_exist.edl"), "{message}");
}

#[test]
fn loader_reports_include_cycles() {
    let mut app = test_app();
    let (_, state) = load_edl(&mut app, "includes/cycle_root.edl");

    let message = failure_message(state);
    assert!(message.contains("ciclo de include"), "{message}");
    assert!(message.contains("cycle_a.edl"), "{message}");
    assert!(message.contains("cycle_b.edl"), "{message}");
}

#[test]
fn loader_rejects_includes_that_escape_the_asset_root() {
    let mut app = test_app();
    let (_, state) = load_edl(&mut app, "includes/escape.edl");

    let message = failure_message(state);
    assert!(
        message.contains("include não pode sair da raiz de assets"),
        "{message}"
    );
    assert!(message.contains("../../outside.edl"), "{message}");
}

#[test]
fn loader_rejects_include_source_switching() {
    let mut app = test_app();
    let (_, state) = load_edl(&mut app, "includes/foreign_source.edl");

    let message = failure_message(state);
    assert!(
        message.contains("include não pode trocar de asset source"),
        "{message}"
    );
}

#[test]
fn resolver_last_insert_wins() {
    let mut resolver = AssetIncludeResolver::new();
    assert!(resolver.is_empty());

    resolver.insert("a.edl", "first");
    assert_eq!(resolver.len(), 1);
    assert_eq!(resolver.resolve("a.edl").expect("fonte"), "first");

    resolver.insert_error("a.edl", IncludeError::not_found("a.edl"));
    assert!(matches!(
        resolver.resolve("a.edl"),
        Err(IncludeError::NotFound { .. })
    ));

    resolver.insert("a.edl", "second");
    assert_eq!(resolver.resolve("a.edl").expect("fonte"), "second");
    assert!(matches!(
        resolver.resolve("missing.edl"),
        Err(IncludeError::NotFound { .. })
    ));
}
