# Integração com Bevy

O crate `entity-lang-bevy` usa **Bevy 0.20** e registra três `AssetLoader`s.

## Plugin

```rust
use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang_bevy::EntityLanguagePlugin;

App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(AssetPlugin::default())
    .add_plugins(EntityLanguagePlugin)
    .run();
```

O `AssetPlugin` deve ser adicionado antes de `EntityLanguagePlugin`.

## Assets

| Extensão | Asset | Conteúdo |
|---|---|---|
| `.edl` | `EdlAsset` | `EdlDocument` |
| `.esl` | `EslAsset` | `EslStylesheet` |
| `.ebl` | `EblAsset` | `EblModule` |

Carregamento:

```rust
fn load(mut registry: ResMut<EntityLanguageRegistry>, assets: Res<AssetServer>) {
    registry.load_edl(&assets, "core.edl");
    registry.load_esl(&assets, "theme.esl");
    registry.load_ebl(&assets, "bandit.ebl");
}
```

## Status

`EntityLanguageStatus` é um resource com três valores:

- `Pending`: handles registrados, carregamento em andamento.
- `Ready`: todos os assets carregados e parseados.
- `Failed`: pelo menos um asset falhou.

O sistema de polling roda em `Update`.

## Acesso aos dados

```rust
fn use_content(
    edl: Res<Assets<EdlAsset>>,
    esl: Res<Assets<EslAsset>>,
    ebl: Res<Assets<EblAsset>>,
) {
    for (_, asset) in edl.iter() {
        let _ = asset.document.entities();
    }
}
```

## Exemplo

```bash
cargo run -p entity-lang-bevy --example load_assets
```

O exemplo configura o `AssetPlugin` para `crates/entity-lang-bevy/assets` e imprime
a contagem de entidades, regras ESL e módulos EBL.

## O que o adapter não faz

- Não executa EBL.
- Não aplica ESL em componentes Bevy automaticamente.
- Não converte EDL em entidades/spawns do mundo.

Essas decisões ficam para o jogo, que conhece seus componentes e sistemas. O adapter
garante o carregamento e a validação dos arquivos.
