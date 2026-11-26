# entity-lang-bevy

Adapter **Bevy 0.20** para o [`entity-lang`](https://crates.io/crates/entity-lang):
loaders de EDL/ESL/EBL, componente de comportamento, tick fixo, eventos, bridge
de host e catálogo de ações.

## Uso

```toml
[dependencies]
entity-lang-bevy = "0.1"
```

```rust
use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang_bevy::{BehaviorPlugin, EntityLanguagePlugin};

App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(AssetPlugin::default())
    .add_plugins(EntityLanguagePlugin)
    .add_plugins(BehaviorPlugin::<MyBridge>::default())
    .run();
```

O jogo implementa `BehaviorBridge` para leituras/sentidos e
`BehaviorEffectHandler` (ou `BehaviorActionCatalog`) para aplicar efeitos. O
runtime do core continua independente de Bevy.

## Exemplos

```bash
cargo run -p entity-lang-bevy --example load_assets
cargo run -p entity-lang-bevy --example patrol
```

README completo, documentação e roadmap:
<https://github.com/AlanSCorreia/entity-lang>.

Licença MIT.
