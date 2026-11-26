# Runtime EBL

O crate `entity-lang` inclui um interpretador determinístico de EBL. O núcleo
continua independente de Bevy/ECS; a integração com o ECS Bevy é a fase 0.3.

## Uso

```rust
use entity_lang::runtime::{EntityId, Event, Runtime, TickConfig};

let module = entity_lang::parse_ebl(source)?;
let runtime = Runtime::new(TickConfig::default());
let mut host = MyHost::default();
let mut instance = runtime.spawn(&module, EntityId(1), &mut host)?;

instance.send(Event::new("damage_taken").with_arg(5.0));
let report = runtime.tick(&mut instance, &mut host)?;

for command in report.commands {
    host.apply(command);
}
```

Para várias entidades que compartilham o mesmo módulo, use
`Runtime::spawn_shared(Arc<EblModule>, EntityId, &mut host)` para não clonar o
AST por instância.

## Contrato do host

`BehaviorHost` é a única fronteira entre EBL e o jogo:

- `resolve` resolve identificadores livres (`player`, `target`, `spawn`);
- `get_member` lê membros (`target.distance`, `self.weapon_reach`);
- `call_function` cobre funções e ações (`find()`, `attack(target)`);
- `call_method` cobre métodos (`actor.inventory.take(item)`);
- `call_sense` recebe o `SenseDecl` declarado (`sight.sees(player)`).

Identificadores ou membros ausentes devem retornar `Value::Null`, não erro. Isso
mantém `target?` e o curto-circuito de `and`/`or` funcionando. Erros de host são
reservados para falhas reais ou ações recusadas.

Leituras acontecem durante o tick. Escritas e ações **não** mutam o jogo
diretamente: elas viram `Command` e são aplicadas depois do commit:

- `Command::Action { name, args }`;
- `Command::Set { target, value }`;
- `Command::Emit { name, args }`.

## Ordem do tick

1. `tick += 1`.
2. `on enter` do state atual, no primeiro tick após o spawn.
3. Handlers de eventos com fase `pre`.
4. Itens do state em ordem de declaração (`when`, `every`, `after`).
5. Timers de módulo, se nenhum state transitou neste tick.
6. Handlers de eventos com fase `post`.
7. Commit de memória e comandos.

Regras:

- uma transição interrompe os itens restantes do state e os timers de módulo do
  tick; `on exit` roda antes da troca e `on enter` do novo state roda em seguida;
- os itens do novo state só são avaliados no tick seguinte;
- handlers `post` ainda rodam depois de uma transição;
- em erro, o tick inteiro é revertido: state, timers, fila de eventos e contador
  de tick voltam ao snapshot; memória e comandos do frame são descartados.

## Estados

Um módulo com states precisa de exatamente um `state (default)`.

- `on enter` e `on exit` executam em ordem de declaração.
- `when guarda -> destino` transiciona; `when guarda { ... }` executa o bloco.
- `else when` é avaliado quando o `when` anterior é falso.
- `return` dentro de um bloco de state encerra o processamento daquele state no
  tick, mas não é uma transição.
- Timers `every`/`after` são escopados ao state e recriados ao entrar em um state.

## Timers

Durações são convertidas para ticks inteiros com `ceil`:

- `ticks` usa o valor diretamente;
- `s` e `ms` usam `TickConfig::ticks_per_second`;
- o mínimo é 1 tick.

`every` dispara no máximo uma vez por tick. Guard falso reprograma o próximo
período. `after` é one-shot; com guard falso, continua vencido e tenta de novo no
tick seguinte. Timers de módulo são globais e não são cancelados por transição de
state.

## Eventos

Eventos são enfileirados com `Instance::send` e processados no próximo tick.

- `phase: pre` roda antes do state; `phase: post` roda depois.
- Sem `phase`, o handler é `pre`.
- Prioridade: `high` > `normal`/sem prioridade > `low`; `priority: N` usa `N`.
- Empates usam a ordem de declaração do handler.
- Parâmetros do handler recebem os argumentos posicionais do evento; argumentos
  faltantes viram `Value::Null`.
- O valor de `return` aparece em `HandlerReport::result`.
- O `TypeRef` declarado em `-> Tipo` é metadado nesta versão; o runtime devolve
  `Value`.

## Memória e transações

Campos de `memory` são por instância. Defaults são avaliados no spawn, na ordem de
declaração, e podem consultar campos anteriores. Campos sem default começam como
`Value::Null`.

`Instance::memory()` devolve o mapa commitado. Para persistência opcional, o host
pode salvar esse mapa e restaurá-lo com `Instance::restore_memory`; a serialização
fica com o jogo.

`transaction`:

- guard falso executa o `else` (quando presente) sem abrir transação;
- o corpo escreve em um frame próprio;
- sucesso faz commit no frame pai;
- `HostError` faz rollback e executa o `else`; sem `else`, o erro sobe;
- `return` dentro do corpo faz commit e retorna;
- transações aninhadas commitam/rollbackam no frame pai.

## Orçamento e determinismo

`TickConfig`:

- `ticks_per_second` (padrão 60) converte `s`/`ms`;
- `instruction_budget` (padrão 10.000) limita avaliações por tick; `0` significa
  ilimitado;
- `trace` (padrão `false`) ativa a coleta de [`TraceEvent`] no `TickReport`.

O orçamento cobre statements, expressões, itens de state, timers e handlers. Ao
estourar, `RuntimeError::BudgetExceeded` (com o `Span` da avaliação que atingiu o
limite) aborta o tick e restaura o snapshot.

O runtime não usa `HashMap` para ordem observável; memória é `BTreeMap`, filas são
`VecDeque` e handlers/timers são ordenados de forma estável por declaração,
prioridade e fase. O teste de replay executa o cenário `bandit` duas vezes e
compara estado, comandos e memória tick a tick.

## Trace por módulo/handler

Com `TickConfig { trace: true, .. }`, o `TickReport` inclui:

- `module`: id do módulo;
- `trace`: `Vec<TraceEvent>` com
  - `HandlerStart { handler, event, phase }` / `HandlerEnd { handler, instructions, result }`;
  - `StateEnter` / `StateExit`;
  - `Transition { from, to, reason }`;
  - `TimerFired { kind, index }`.
- `HandlerReport::instructions`: custo do handler no tick (incluindo a guarda).

O trace é opcional para não pagar alocação em produção. A ordem dos eventos é a
mesma ordem determinística do scheduler.

## Perfil de custo por handler

Ative com `Instance::enable_profiling()`. O perfil agrega os ticks bem-sucedidos;
ticks com erro/rollback não entram.

```rust
instance.enable_profiling();
// ... runtime.tick(...)
let profile = instance.profile().unwrap();
for handler in profile.handlers() {
    println!(
        "handler {} {} calls={} total={} max={} avg={:.1}",
        handler.handler,
        handler.event,
        handler.calls,
        handler.total_instructions,
        handler.max_instructions,
        handler.average_instructions(),
    );
}
```

- `CostProfile` guarda `module`, `ticks`, `total_instructions` e um mapa
  determinístico (`BTreeMap`) por índice de handler.
- `HandlerCost` guarda `calls`, `total_instructions`, `max_instructions`,
  `last_instructions` e `average_instructions()`.
- Só handlers executados entram; tentativas com guarda falsa não são contadas.
- `reset_profile` limpa mantendo o profiling ligado; `take_profile` remove;
  `disable_profiling` desliga.
- Funciona com `trace` desligado; o custo vem de `HandlerReport::instructions`.

## Limitações desta versão

- Unidades (`blocks/s`, `deg`, `%`) são metadados; não há análise dimensional.
- `TypeRef` de memória, parâmetros e resultado não é validado em runtime.
- Não há serialização embutida de memória; o host fornece o formato.
- O adapter Bevy tem `BehaviorInstance`, tick, eventos
  (`BehaviorEvent`/`BehaviorEmit`), `BehaviorEffectHandler`, catálogo de ações e
  o exemplo `patrol` (0.3 concluída). Sentidos continuam responsabilidade da
  `BehaviorBridge` do jogo.
