# entity-lang

Linguagens de conteúdo declarativas para jogos com ECS, independentes de engine.

O projeto nasceu do que já funcionava no **voxel-craft** (parser VML, cascata VSS e o
desenho da linguagem de comportamento), mas foi separado e renomeado para servir
qualquer jogo com estrutura de entidades e componentes.

## As três linguagens

| Linguagem | Extensão | Papel |
|---|---|---|
| **EDL** — Entity Definition Language | `.edl` | Entidades, classes, componentes e dados declarativos |
| **ESL** — Entity Style Language | `.esl` | Cascata de propriedades com domínios `stats` e `visual` |
| **EBL** — Entity Behavior Language | `.ebl` | Módulos de comportamento: estados, eventos, timers, memória e transações |

O núcleo não depende de Bevy. A integração fica no crate separado
`entity-lang-bevy`.

## Estado desta versão

- Parsers, ASTs, spans e validação para EDL, ESL e EBL.
- Cascata ESL `(base + adds) * multipliers` no domínio `stats`.
- Domínio `visual` separado, sem modificadores numéricos.
- EBL estrutural com validação de estados, transições, timers e símbolos.
- Loaders de asset Bevy 0.20 para `.edl`, `.esl` e `.ebl`.
- Exemplo Bevy que carrega os três formatos.

Fora do escopo desta versão:

- Execução de comportamento (runtime de estados/eventos/timers).
- Codegen, LSP, formatter e hot reload.
- Compatibilidade com VML/VSS/VAI/VSL antigos. O contrato é somente V2.

## Workspace

```text
crates/
  entity-lang/        # core: parsers, AST, validação, cascata
  entity-lang-bevy/   # adapter Bevy 0.20: AssetLoader, Plugin, Registry
docs/
  language-spec.md
  bevy-integration.md
  migration-from-voxel-craft.md
```

## Uso rápido

```bash
cargo test --workspace
cargo run -p entity-lang-bevy --example load_assets
```

Saída esperada do exemplo:

```text
entity-lang OK: entities=3 esl_rules=5 ebl_modules=1
```

## Bevy

```rust
use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use entity_lang_bevy::{EntityLanguagePlugin, EntityLanguageRegistry, EntityLanguageStatus};

fn main() {
    App::new()
        .add_plugins(MinimalPlugins)
        .add_plugins(AssetPlugin::default())
        .add_plugins(EntityLanguagePlugin)
        .add_systems(Startup, load)
        .run();
}

fn load(mut registry: ResMut<EntityLanguageRegistry>, assets: Res<AssetServer>) {
    registry.load_edl(&assets, "core.edl");
    registry.load_esl(&assets, "theme.esl");
    registry.load_ebl(&assets, "bandit.ebl");
}
```

O recurso `EntityLanguageStatus` passa de `Pending` para `Ready` ou `Failed`.
Os assets ficam disponíveis em `Assets<EdlAsset>`, `Assets<EslAsset>` e
`Assets<EblAsset>`.

## Exemplos de sintaxe

EDL:

```xml
<edl version="1" namespace="demo">
  <body>
    <entity id="player" class="actor">
      <component name="health" max="100" />
    </entity>
  </body>
</edl>
```

ESL:

```css
@domain stats;
entity.actor { health: 100; speed: 4.5 units/s; }
entity.actor:burning { health: *0.5; }

@domain visual;
#demo::player { tint: "#00ff00"; }
```

EBL:

```text
module bandit {
  state patrol (default) {
    when sight.sees(player) -> combat
    every 1.0s { wander(around: spawn, radius: 12.0 blocks) }
  }

  state combat {
    when target? and target.distance <= self.weapon_reach {
      attack(target)
    } else when target? {
      chase(target, speed: 1.15 blocks/s)
    }
  }
}
```

## Documentação

- [`docs/language-spec.md`](docs/language-spec.md) — sintaxe e semântica de EDL, ESL e EBL.
- [`docs/bevy-integration.md`](docs/bevy-integration.md) — plugin, loaders e status.
- [`docs/roadmap.md`](docs/roadmap.md) — runtime ECS, ferramentas e estabilização.
- [`docs/migration-from-voxel-craft.md`](docs/migration-from-voxel-craft.md) — o que foi portado e o que mudou.

## CI local

```bash
./tools/ci.sh
```

O script roda `fmt`, `clippy`, testes do workspace e `check` do exemplo Bevy.

## Licença

MIT. Veja [`LICENSE`](LICENSE).
