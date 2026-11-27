# entity-lang

Parsers, AST, validação e runtime determinístico para as linguagens declarativas
**EDL**, **ESL** e **EBL**, voltadas a jogos com ECS. O núcleo não depende de
Bevy ou de engine.

- **EDL** (`.edl`): entidades, classes, componentes e hierarquia.
- **ESL** (`.esl`): cascata de estilos com domínios `stats` e `visual`.
- **EBL** (`.ebl`): módulos de comportamento com estados, eventos, timers,
  memória, transações e orçamento.

## Uso

```toml
[dependencies]
entity-lang = "0.2"
```

```rust
use entity_lang::{parse_ebl, EntityId, Runtime, TickConfig};

let module = parse_ebl(source)?;
let runtime = Runtime::new(TickConfig::default());
let mut instance = runtime.spawn(&module, EntityId(1), &mut host)?;
let report = runtime.tick(&mut instance, &mut host)?;
```

O runtime é determinístico e recebe leituras/efeitos por `BehaviorHost`.
Ações/escritas viram `Command` e são aplicadas pelo host.

## Ferramentas

- `entity-lang-fmt`: formatter de EDL/ESL/EBL com `--check`.
- `entity-lang-complete`: autocomplete de `NAMESPACE::valor`.

README completo, documentação, exemplos e roadmap:
<https://github.com/AlanSCorreia/entity-lang>.

Licença MIT.
