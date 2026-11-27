# entity-lang

> **Status: congelado em 2026-11-27.** Experimento pessoal encerrado; não há
> suporte, desenvolvimento nem publicação de novas versões. O código fica como
> referência de estudo. As versões `0.1.0` publicadas no crates.io devem ser
> *yanked* (veja o comando em [`docs/status.md`](docs/status.md)).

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

Publicado no crates.io como `entity-lang 0.1.0` e `entity-lang-bevy 0.1.0`.

- Parsers, ASTs, spans e validação para EDL, ESL e EBL.
- Cascata ESL `(base + adds) * multipliers` no domínio `stats`.
- Domínio `visual` separado, sem modificadores numéricos.
- EBL estrutural com validação de estados, transições, timers e símbolos.
- Runtime EBL determinístico: scheduler, estados, timers, eventos, memória,
  transações, orçamento e replay.
- Loaders de asset Bevy 0.20 para `.edl`, `.esl` e `.ebl`.
- Adapter Bevy com `BehaviorInstance`, tick em `FixedUpdate`, eventos
  `BehaviorEvent`/`BehaviorEmit`, mapeamento de efeitos via
  `BehaviorEffectHandler` e catálogo de ações.
- Exemplo Bevy que carrega os três formatos e exemplo headless `patrol`
  (patrulha, combate e busca).
- Formatter de layout para EDL/ESL/EBL e CLI `entity-lang-fmt` com `--check`.
- Diagnósticos com spans em parsers, validação e runtime.
- Autocomplete de `NAMESPACE::valor` e de componentes/campos do schema
  (engine + CLI `entity-lang-complete`).
- Trace opcional por módulo/handler (`TickConfig::trace`, `TickReport::trace`).
- Perfil de custo por handler (`Instance::enable_profiling`, `CostProfile`).
- Schema versionado (`SCHEMA_VERSION = 2`, faixa pública
  `MIN_SCHEMA_VERSION..=MAX_SCHEMA_VERSION`) com `version` no EBL, `@version`
  no ESL e política de depreciação documentada.
- EDL v2 opcional com bloco `<schema>` (`<component>`/`<field>`), exposto em
  `EdlDocument.schema`, com validação tipada de instâncias e arquivos v1
  válidos.
- Validação ESL contra schema (`validate_esl_against`): propriedade, domínio,
  unidade e faixa.
- Referências de entidade tipadas (`scope="entity"`) validadas após
  includes/extends.
- Includes EDL com `IncludeResolver` injetado (core sem filesystem) e detecção
  de ciclo.
- Resolver de includes no adapter Bevy via `LoadContext`/`AssetServer`, com
  caminhos relativos ao arquivo declarante e arquivos incluídos como
  dependências do loader.
- Composição EDL com `extends`/prefabs, merge determinístico e detecção de
  ciclo.
- Schema de componentes em runtime (`SchemaCatalog`, `FieldType`), com
  inferência best-effort a partir das instâncias do EDL v1.
- ESL v2 opt-in com expressões `calc()`, `clamp()` e `var(--x)` no AST, sem
  alterar o significado de símbolos em v1, avaliador determinístico com
  detecção de ciclo/profundidade, cascata de custom properties,
  `@layer`/`@cascade strict`, validação tipada contra schema (cor, enum,
  referência e faixa), autocomplete v2, golden files, seletores com
  ancestrais/combinadores/`:not`/`:is`, aplicação automática no adapter Bevy
  (`EslBinding`/`EslResolved`) e mapeamento para componentes ECS
  (`ComponentBinding`).
- Golden files EDL/ESL/EBL e testes de compatibilidade/format/idempotência.
- Guias de modding e sandbox para conteúdo de terceiros.
- Crates preparados para publicação (README/LICENSE por crate, metadados e
  changelog).

Fora do escopo desta versão:

- Codegen, LSP completo e hot reload.
- Compatibilidade com VML/VSS/VAI/VSL antigos. O contrato é somente V2.

## Workspace

```text
crates/
  entity-lang/        # core: parsers, AST, validação, cascata, runtime EBL
  entity-lang-bevy/   # adapter Bevy 0.20: AssetLoader, Plugin, BehaviorInstance, tick
docs/
  language-spec.md
  runtime.md
  formatter.md
  completion.md
  versioning.md
  golden-tests.md
  modding.md
  sandbox.md
  publishing.md
  bevy-integration.md
  migration-from-voxel-craft.md
```

## Uso rápido

```bash
cargo test --workspace
cargo run -p entity-lang-bevy --example load_assets
cargo run -p entity-lang-bevy --example patrol
cargo run -p entity-lang --bin entity-lang-fmt -- --check crates/entity-lang-bevy/assets/*.ebl
cargo run -p entity-lang --bin entity-lang-complete -- exemplo.ebl 42 --value SKILL::woodcutting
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

## Runtime EBL (core)

O runtime é independente de Bevy e recebe leituras/efeitos por um
`BehaviorHost`. Ações e escritas viram `Command` e são aplicadas depois do tick.

```rust
use entity_lang::runtime::{EntityId, Event, Runtime, TickConfig};

let module = entity_lang::parse_ebl(source)?;
let runtime = Runtime::new(TickConfig::default());
let mut instance = runtime.spawn(&module, EntityId(1), &mut host)?;

instance.send(Event::new("damage_taken").with_arg(5.0));
let report = runtime.tick(&mut instance, &mut host)?;
for command in report.commands {
    host.apply(command);
}
```

O contrato de `BehaviorHost`, ordem do tick, timers, transações e orçamento está
em [`docs/runtime.md`](docs/runtime.md).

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
- [`docs/runtime.md`](docs/runtime.md) — interpretador, host, tick, timers, transações e orçamento.
- [`docs/formatter.md`](docs/formatter.md) — formatter de layout e CLI `entity-lang-fmt`.
- [`docs/completion.md`](docs/completion.md) — autocomplete de `NAMESPACE::valor` e CLI `entity-lang-complete`.
- [`docs/versioning.md`](docs/versioning.md) — schema, compatibilidade e depreciação.
- [`docs/golden-tests.md`](docs/golden-tests.md) — fixtures canônicas e atualização de goldens.
- [`docs/modding.md`](docs/modding.md) — autoria de mods com EDL/ESL/EBL.
- [`docs/sandbox.md`](docs/sandbox.md) — modelo de ameaça e checklist de segurança.
- [`docs/publishing.md`](docs/publishing.md) — checklist de release e publicação no crates.io.
- [`docs/known-limitations.md`](docs/known-limitations.md) — limitações aceitas e dívidas de API.
- [`CHANGELOG.md`](CHANGELOG.md) — histórico de versões.
- [`docs/bevy-integration.md`](docs/bevy-integration.md) — plugin, loaders, `BehaviorInstance`, tick e `BehaviorBridge`.
- [`docs/roadmap.md`](docs/roadmap.md) — próximas fases, ferramentas e estabilização.
- [`docs/migration-from-voxel-craft.md`](docs/migration-from-voxel-craft.md) — o que foi portado e o que mudou.

## CI local

```bash
./tools/ci.sh
```

O script roda `fmt`, `clippy`, testes do workspace e `check` do exemplo Bevy.

## Licença

MIT. Veja [`LICENSE`](LICENSE).
