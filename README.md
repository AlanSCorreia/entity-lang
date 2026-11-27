# entity-lang

Três linguagens declarativas e um runtime determinístico para descrever
entidades, valores e comportamentos de jogos com ECS — sem recompilar o jogo
para cada mudança de conteúdo.

O núcleo (`entity-lang`) não depende de engine. A integração com Bevy 0.20 fica
em um crate separado (`entity-lang-bevy`).

## O problema que ele resolve

Em um jogo com ECS, três coisas costumam ficar espalhadas entre código, tabelas
e arquivos de configuração:

1. **Quais entidades existem** e quais componentes/dados cada uma tem.
2. **Como valores são calculados** a partir de estado (buff, classe, nível).
3. **Como a entidade se comporta** ao longo do tempo (patrulhar, perseguir,
   atacar, fugir).

O projeto separa essas três responsabilidades em três formatos declarativos,
com validação, spans de erro e um runtime que pode ser testado sem engine.

| Linguagem | Extensão | Responsabilidade |
|---|---|---|
| **EDL** — Entity Definition Language | `.edl` | Entidades, classes, componentes, prefabs e schema |
| **ESL** — Entity Style Language | `.esl` | Cascata de valores por seletor e domínio |
| **EBL** — Entity Behavior Language | `.ebl` | Estados, eventos, timers, memória e transações |

## Começando

Requisitos: Rust 1.97+.

```bash
git clone https://github.com/AlanSCorreia/entity-lang
cd entity-lang

cargo test --workspace
cargo run -p entity-lang-bevy --example load_assets
cargo run -p entity-lang-bevy --example patrol
```

O primeiro exemplo carrega os três formatos e imprime:

```text
entity-lang OK: entities=3 esl_rules=5 ebl_modules=1
```

O segundo simula uma entidade que patrulha, entra em combate e volta a
patrulhar, com tick fixo e determinístico.

## Um exemplo mínimo

**EDL** — o mundo:

```xml
<edl version="2" namespace="demo">
  <schema>
    <component name="health">
      <field name="max" type="f32" default="100" min="0" />
    </component>
  </schema>
  <body>
    <entity id="player" class="actor">
      <component name="health" max="100" />
    </entity>
  </body>
</edl>
```

**ESL** — os valores:

```css
@version 2;
@domain stats;

entity.actor { health: 100; }
entity.actor:burning { health: *0.5; }
#demo::player { health: +20; }
```

Com o player em `burning`, a cascata resolve `(100 + 20) * 0.5 = 60`.

**EBL** — o comportamento:

```text
module bandit {
  state patrol (default) {
    when target? -> combat
    every 1.0s { wander(around: spawn, radius: 12.0) }
  }

  state combat {
    when target? and target.distance <= 2.0 {
      attack(target)
    } else {
      chase(target, speed: 1.15)
    }
  }
}
```

O jogo implementa `BehaviorHost` para leituras e recebe `Command`s (ações,
escritas e eventos) depois de cada tick. O runtime nunca muta o mundo
diretamente.

## Como as peças se encaixam

```text
.edl  ──parse──► EdlDocument ──schema──┐
                                       ├──► validação de instâncias
.esl  ──parse──► EslStylesheet ────────┘
                          │
                          ▼
                   cascata por seletor

.ebl  ──parse──► EblModule ──► Runtime ──tick──► CommandBuffer ──► host
                                  │
                                  └── estado, memória, timers, eventos
```

No adapter Bevy, `BehaviorInstance` roda em `FixedUpdate`; `EslBinding` resolve
a cascata por entidade e `ComponentBinding` aplica os campos nos componentes
ECS.

## Para quem está aprendendo

O código foi organizado para ser lido em camadas. Sugestão de ordem:

1. `crates/entity-lang/src/span.rs` e `error.rs` — como erros carregam posição.
2. `edl.rs` — parser XML-like, schema, `extends` e includes.
3. `esl.rs` — lexer/parser CSS-like e a cascata.
4. `ebl/` — lexer, parser, AST e validação.
5. `runtime/` — `eval.rs` (execução), `host.rs` (fronteira com o jogo) e
   `mod.rs` (tick, timers, eventos).
6. `schema.rs` e `completion.rs` — validação tipada e ferramentas.
7. `crates/entity-lang-bevy/src/behavior.rs` — como um adapter ECS se conecta.

Testes úteis como mapa:

```bash
cargo test -p entity-lang --test runtime   # ciclo de vida EBL e replay
cargo test -p entity-lang --test golden    # compatibilidade de formato
cargo test -p entity-lang --test esl       # cascata e expressões
cargo test -p entity-lang-bevy --test behavior
```

## API principal

```rust
use entity_lang::{parse_edl, parse_esl, parse_ebl, validate_esl_against};
```

```rust
use entity_lang::runtime::{EntityId, Event, Runtime, TickConfig};

let module = parse_ebl(source)?;
let runtime = Runtime::new(TickConfig::default());
let mut instance = runtime.spawn(&module, EntityId(1), &mut host)?;

instance.send(Event::new("damage_taken").with_arg(5.0));
let report = runtime.tick(&mut instance, &mut host)?;
for command in report.commands {
    host.apply(command);
}
```

No Bevy:

```rust
App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(AssetPlugin::default())
    .add_plugins(EntityLanguagePlugin)
    .add_plugins(BehaviorPlugin::<MyBridge>::default())
    .run();
```

## Ferramentas

```bash
# formatter (layout; preserva comentários)
cargo run -p entity-lang --bin entity-lang-fmt -- assets/core.edl

# autocomplete de NAMESPACE::valor ou de propriedades do schema
cargo run -p entity-lang --bin entity-lang-complete -- arquivo.ebl 42 \
  --value SKILL::woodcutting
```

## Documentação

- [`docs/language-spec.md`](docs/language-spec.md) — sintaxe e semântica.
- [`docs/runtime.md`](docs/runtime.md) — tick, host, timers, transações.
- [`docs/bevy-integration.md`](docs/bevy-integration.md) — plugin e adapter.
- [`docs/formatter.md`](docs/formatter.md) e [`docs/completion.md`](docs/completion.md) — ferramentas.
- [`docs/versioning.md`](docs/versioning.md) — schema e compatibilidade.
- [`docs/modding.md`](docs/modding.md) e [`docs/sandbox.md`](docs/sandbox.md) — conteúdo de terceiros.
- [`docs/known-limitations.md`](docs/known-limitations.md) — o que não é suportado.
- [`docs/roadmap.md`](docs/roadmap.md) — fases concluídas e próximas.
- [`CHANGELOG.md`](CHANGELOG.md) — histórico.

## Estado

Versão atual: **0.2.0**. Schema estável: **2** (arquivos v1 continuam válidos).

- Core independente de engine; adapter Bevy 0.20 separado.
- EDL com schema tipado, prefabs, includes e referências.
- ESL com cascata, camadas, expressões e aplicação automática no Bevy.
- EBL com runtime determinístico, replay, orçamento e perfil por handler.
- 236 testes, golden files e CI local (`./tools/ci.sh`).

Itens fora do escopo e dívidas conhecidas estão em
[`docs/known-limitations.md`](docs/known-limitations.md).

## Licença

MIT. Veja [`LICENSE`](LICENSE).
