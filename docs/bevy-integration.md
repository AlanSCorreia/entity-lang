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

O `EdlLoader` usa `parse_edl_unresolved` para descobrir a árvore de includes e
depois `parse_edl_with_includes`: o documento entregue já tem `<include>`
expandidos, `extends` resolvidos e instâncias de schema validadas. Cada `src` é
resolvido relativo ao arquivo que o declara (inclusive em includes aninhados) e
lido com `LoadContext::read_asset_bytes`, que registra o arquivo como dependência
do loader — hot reload e `LoadedWithDependencies` consideram os incluídos.
Include ausente, ciclo, versão incompatível ou erro de parse viram `Diagnostic`
com o span do `<include>`.

Por segurança, o resolver rejeita `..` que escape da raiz de assets e troca de
asset source (`outro://...`), evitando path traversal e leitura de fontes não
permitidas pelo mod.

Hosts que compõem EDL fora do loader podem montar um `AssetIncludeResolver` com
os mesmos fontes e chamar `parse_edl_with_includes` diretamente.

`EdlAsset::document` contém as entidades compostas; prefabs permanecem no
documento e podem ser filtrados com
`document.prefabs()`/`document.spawnable_entities()` (iteradores achatados, que
incluem entidades aninhadas).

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

## Schema de componentes (EDL v2)

O EDL v2 pode declarar um bloco `<schema>`:

```xml
<edl version="2" namespace="core">
  <schema>
    <component name="health">
      <field name="max" type="int" min="0" max="100" required="true" />
      <field name="speed" type="float" min="0" unit="units/s" />
    </component>
  </schema>
  <body>
    <entity id="player"><component name="health" max="80" speed="4.5" /></entity>
  </body>
</edl>
```

- O `EdlLoader` usa `parse_edl`, então um `<schema>` inválido (tipo, `min`/`max`,
  `required`, `default`) ou uma instância incompatível (tipo, faixa, campo
  obrigatório ausente, campo desconhecido) falha no carregamento do asset com
  `Diagnostic` e span.
- O schema fica em `EdlAsset::document.schema` (`Option<SchemaCatalog>`).
- `SchemaCatalog::from_edl` devolve o schema explícito quando existe; em EDL v1
  sem `<schema>`, infere componentes/campos best-effort das instâncias.
- v1 continua válido; `<schema>` exige `version="2"`.

O adapter não aplica o schema automaticamente ao ECS, nem associa campos a
componentes Bevy. O jogo decide como usar `SchemaCatalog` (validação adicional,
tooling, geração de UI etc.).

### Validar ESL contra o schema

Os assets ESL não têm referência automática ao EDL. Depois que ambos estiverem
`Ready`, o jogo pode validar as declarações:

```rust
use bevy::prelude::*;
use entity_lang::{validate_esl_against, SchemaCatalog};
use entity_lang_bevy::{EdlAsset, EslAsset};

fn validate_theme(edl: Res<Assets<EdlAsset>>, esl: Res<Assets<EslAsset>>) {
    let Some((_, edl)) = edl.iter().next() else {
        return;
    };
    let Some((_, esl)) = esl.iter().next() else {
        return;
    };
    let schema = SchemaCatalog::from_edl(&edl.document);
    if let Err(error) = validate_esl_against(&esl.stylesheet, &schema) {
        error!("ESL incompatível com o schema: {error}");
    }
}
```

A validação cobre propriedade existente, domínio (`stats` só numérico),
unidade e faixa; modificadores `+`/`*` só valem em `stats`. A propriedade é
resolvida pelo nome em todos os componentes, aceitando se ao menos um campo
correspondente aceitar. Ela é opcional e independente do carregamento; erros de
ESL estrutural continuam sendo rejeitados pelo `EslLoader`.

Para autocomplete de schema na CLI:

```bash
cargo run -p entity-lang --bin entity-lang-complete -- \
  assets/theme.esl <offset> --schema assets/core.edl
```

## Aplicação automática de ESL (`EslBinding`)

O componente `EslBinding` associa uma entidade a um `EslAsset` e a um sujeito de
seletor. O sistema `resolve_esl_bindings` roda em `Update` no `EslResolveSet` e
publica o resultado em `EslResolved`.

```rust
use bevy::prelude::*;
use entity_lang_bevy::{EslAsset, EslBinding, EslResolved};

fn bind_entity(mut commands: Commands, theme: Handle<EslAsset>) {
    let parent = commands
        .spawn(EslBinding::new(theme.clone()).with_class("container"))
        .id();
    commands.spawn((
        ChildOf(parent),
        EslBinding::new(theme)
            .with_id("core::player")
            .with_class("actor")
            .with_state("burning")
            .with_attribute("level", "3"),
    ));
}

fn read_style(query: Query<&EslResolved>) {
    for resolved in &query {
        let _speed = resolved.stats.get("speed");
        let _tint = resolved.visuals.get("tint");
        for error in &resolved.errors {
            error!("ESL: {}: {}", error.property, error.message);
        }
    }
}
```

- `EslBindingSubject` começa com tag `entity`, id vazio, sem classes/states e
  sem atributos; use os builders `with_tag`/`with_id`/`with_class`/`with_state`/
  `with_attribute`.
- Os ancestrais vêm da hierarquia `ChildOf`, do pai imediato para a raiz.
  Ancestrais sem `EslBinding` entram como gaps: `>` exige o pai real e
  descendente atravessa o gap.
- `EslResolved` contém `stats: BTreeMap<String, f32>`,
  `visuals: BTreeMap<String, EslValue>`, `custom_properties` crus e `errors`
  determinísticos/deduplicados. Propriedades que não casam com nenhuma regra não
  aparecem.
- O sistema recalcula quando o `EslBinding` (da própria entidade ou de um
  ancestral) muda, quando a hierarquia/reparent muda, e quando o asset é
  adicionado/modificado/carregado. Remove `EslResolved` quando o asset ou o
  próprio binding é removido, ou quando o binding troca para um asset ainda não
  carregado. Eventos de asset são observados no update seguinte.
- `Commands` são diferidos: sistemas de jogo devem rodar depois de
  `EslResolveSet` (ou ler no frame seguinte) para observar `EslResolved`.
- O mapeamento de valores resolvidos para componentes ECS do jogo é feito por
  `ComponentBinding`/`ComponentBindingRegistry` (abaixo).

## Mapeamento para componentes ECS (`ComponentBinding`)

`ComponentBinding` escreve um campo resolvido no componente do jogo. O registry
mapeia nomes de campo (os mesmos usados no EDL/schema e no ESL) para bindings:

```rust
use bevy::prelude::*;
use entity_lang::EslValue;
use entity_lang_bevy::{
    ComponentBinding, ComponentBindingRegistry, EslApplySet, EslResolved,
};

#[derive(Component)]
struct Speed(f32);

struct SpeedBinding;

impl ComponentBinding for SpeedBinding {
    fn apply_stat(&mut self, world: &mut World, entity: Entity, value: f32) {
        world.entity_mut(entity).insert(Speed(value));
    }

    fn apply_visual(&mut self, world: &mut World, entity: Entity, value: &EslValue) {
        // Implemente apenas o domínio que o componente usa.
        let _ = (world, entity, value);
    }
}

fn register(mut registry: ResMut<ComponentBindingRegistry>) {
    registry.register("speed", SpeedBinding);
}
```

- O sistema aplica em `Update`, no `EslApplySet`, depois de `EslResolveSet`.
  Sistemas que leem os componentes resultantes devem rodar depois de
  `EslApplySet`.
- `apply_stat` recebe o `f32` resolvido de `stats`; `apply_visual` recebe o
  `EslValue` vencedor de `visual`. Se o mesmo campo tiver os dois, stats são
  aplicados antes do visual.
- Campos sem valor resolvido não são aplicados, mas valores aplicados
  anteriormente **não são revertidos** quando um seletor deixa de casar; o jogo
  deve resetar o componente explicitamente se precisar.
- Registrar/substituir/remover binding incrementa a revisão e força reaplicação;
  `invalidate()` faz o mesmo após mudanças internas via interior mutability.
  Remover um binding **não** reverte componentes já escritos.
- Durante `apply_stat`/`apply_visual` o `ComponentBindingRegistry` fica
  temporariamente removido do `World`; o binding deve guardar o estado de que
  precisa. Despachar a entidade corrente interrompe os campos restantes dela.
- O registry é determinístico (`BTreeMap`) e expõe `contains`, `remove`, `names`,
  `len`, `is_empty`, `revision` e `invalidate`.

## Runtime de comportamento (0.3)

O adapter inclui o componente `BehaviorInstance` e o `BehaviorPlugin`. O jogo
implementa `BehaviorBridge` para ler seus componentes/resources e transformar
chamadas EBL em comandos.

```rust
use bevy::prelude::*;
use entity_lang::runtime::{CallArg, CommandBuffer, HostError, Value};
use entity_lang_bevy::{BehaviorBridge, BehaviorInstance, BehaviorPlugin};

#[derive(Resource, Default)]
struct MyBridge;

impl BehaviorBridge for MyBridge {
    fn get_member(
        &mut self,
        world: &mut World,
        entity: Entity,
        receiver: &Value,
        member: &str,
    ) -> Result<Value, HostError> {
        // leia componentes/resources do jogo
        Ok(Value::Null)
    }

    fn call_function(
        &mut self,
        world: &mut World,
        entity: Entity,
        name: &str,
        args: &[CallArg],
        commands: &mut CommandBuffer,
    ) -> Result<Value, HostError> {
        commands.action(name, args.to_vec());
        Ok(Value::Null)
    }
}

App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(BehaviorPlugin::<MyBridge>::default())
    .run();
```

Spawn (de um sistema exclusivo ou startup com `&mut World`):

```rust
let behavior = BehaviorInstance::spawn::<MyBridge>(world, entity, &module)?;
world.entity_mut(entity).insert(behavior);
```

`BehaviorInstance::spawn` retorna `BehaviorSpawnError::MissingBridge` se a bridge
não estiver no `World`; ele nunca cria uma bridge default. Isso também vale para
chamadas feitas de dentro da própria bridge durante o tick.

- O tick roda em `FixedUpdate`, no `BehaviorTickSet`.
- `BehaviorRuntime` usa 64 Hz por padrão (o mesmo default do `FixedUpdate`);
  ajuste `ticks_per_second` se o jogo usar outro rate.
- Comandos viram `Messages<BehaviorCommand>`; erros viram
  `Messages<BehaviorError>`.
- O bridge é removido do `World` durante o tick para poder receber
  `&mut World`. Prefira `CommandBuffer` para efeitos transacionais; mutações
  diretas no mundo não são revertidas por `transaction`.
- O componente `BehaviorInstance` permanece no lugar; o tick move o `Instance`
  internamente e usa `bypass_change_detection`, então observers de lifecycle e
  `Changed<BehaviorInstance>` não disparam a cada tick. Durante o tick,
  `BehaviorInstance::instance` fica temporariamente `None`.
- Use o mesmo tipo `B` em `BehaviorPlugin::<B>` e `BehaviorInstance::spawn::<B>`.

### Eventos Bevy ↔ EBL

Bevy → EBL: envie uma message `BehaviorEvent` com a entidade alvo.

```rust
use entity_lang_bevy::BehaviorEvent;

app.world_mut().write_message(
    BehaviorEvent::new(entity, "damage_taken").with_arg(5.0),
);
```

O encaminhamento roda em `PreUpdate`, no `BehaviorEventSet`, antes do
`RunFixedMainLoop`. Messages escritas em `Update` são encaminhadas no
`PreUpdate` do frame seguinte e não se perdem em frames sem passo fixo. Para o
mesmo step, escreva em `PreUpdate` antes de `BehaviorEventSet` ou chame
`BehaviorInstance::send` diretamente; messages escritas em `FixedUpdate` entram
no próximo frame.

EBL → Bevy: um `Command::Emit` produz uma message `BehaviorEmit`
(`entity`, `tick`, `name`, `args`). O `BehaviorCommand` original também continua
sendo emitido.

```rust
use entity_lang_bevy::BehaviorEmit;

fn on_emit(mut emits: MessageReader<BehaviorEmit>) {
    for emit in emits.read() {
        info!("{} emitiu {}", emit.entity, emit.name);
    }
}
```

### Efeitos

O `BehaviorEffectPlugin<H>` consome `BehaviorCommand` em `Update`, no
`BehaviorCommandSet`, e entrega `Action`/`Set`/`Emit` ao `BehaviorEffectHandler`.
O handler roda em sistema exclusivo e pode consultar/mutar o `World`
imediatamente.

```rust
use bevy::prelude::*;
use entity_lang::runtime::{CallArg, CommandTarget, Value};
use entity_lang_bevy::{BehaviorEffectHandler, BehaviorEffectPlugin};

#[derive(Resource, Default)]
struct MyEffects;

impl BehaviorEffectHandler for MyEffects {
    fn action(&mut self, world: &mut World, entity: Entity, name: &str, _args: &[CallArg]) {
        if name == "heal" {
            if let Some(mut health) = world.get_mut::<Health>(entity) {
                health.0 += 10.0;
            }
        }
    }

    fn set(
        &mut self,
        world: &mut World,
        entity: Entity,
        target: &CommandTarget,
        value: &Value,
    ) {
        // aplique o campo conforme o componente do jogo
    }

    fn emit(&mut self, _world: &mut World, _entity: Entity, _name: &str, _args: &[CallArg]) {}
}

App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(BehaviorPlugin::<MyBridge>::default())
    .add_plugins(BehaviorEffectPlugin::<MyEffects>::default());
```

- Adicione `BehaviorEffectPlugin` depois de `BehaviorPlugin`; ele usa a message
  `BehaviorCommand` registrada pelo primeiro.
- O handler é removido do `World` durante o dispatch. Se precisar ler o próprio
  handler como resource, guarde os dados em outro lugar.
- `BehaviorCommand`/`BehaviorEmit` continuam disponíveis para quem preferir
  tratar os efeitos manualmente.
- Sistemas do jogo que devem ver as mutações do handler rodam depois de
  `BehaviorCommandSet`.

### Catálogo de ações

`BehaviorActionCatalog` registra ações por nome e implementa
`BehaviorEffectHandler` (apenas `Action`; `Set`/`Emit` são no-op).

```rust
let mut catalog = app.world_mut().resource_mut::<BehaviorActionCatalog>();
catalog.register("heal", |world, entity, args| {
    if let Some(mut health) = world.get_mut::<Health>(entity) {
        health.0 += 10.0;
    }
});
```

Para usar o catálogo como handler:

```rust
App::new()
    .add_plugins(MinimalPlugins)
    .add_plugins(BehaviorPlugin::<MyBridge>::default())
    .add_plugins(BehaviorEffectPlugin::<BehaviorActionCatalog>::default());
```

- O catálogo usa `BTreeMap`, então `names()` é determinístico.
- A closure recebe `&mut World`, a entidade dona e os `CallArg` avaliados.
- `register`, `remove`, `contains`, `len`, `is_empty`, `names` e `dispatch`
  estão disponíveis.
- O catálogo é removido do `World` durante o dispatch; registre ações em
  startup/fora do handler. Para `Set`/`Emit`, embuta o catálogo em um
  `BehaviorEffectHandler` próprio e delegue `action` para `dispatch`.
- A bridge pode consultar `BehaviorActionCatalog::contains` para distinguir uma
  ação de uma função pura, quando o catálogo estiver no `World`.

## Exemplos

Carregamento dos três formatos:

```bash
cargo run -p entity-lang-bevy --example load_assets
```

O exemplo configura o `AssetPlugin` para `crates/entity-lang-bevy/assets` e imprime
a contagem de entidades, regras ESL e módulos EBL.

Simulação headless de patrulha/combate:

```bash
cargo run -p entity-lang-bevy --example patrol
```

O `patrol` usa o runtime, a bridge, o catálogo de ações e o `bandit.ebl`:
o bandit patrulha, vê o player, entra em combate, persegue/ataca, perde o alvo,
vai para busca e volta a patrulhar. Ele roda em ticks fixos e imprime transições
de estado e efeitos no terminal.

## O que o adapter não faz

- Não traz sentidos prontos; o jogo implementa `BehaviorBridge`.
- Não aplica ESL em componentes Bevy automaticamente.
- Não converte EDL em entidades/spawns do mundo.
- Não mapeia campos do `<schema>` para componentes ECS; o schema é validado no
  carregamento e exposto em `EdlAsset::document.schema`.

Essas decisões ficam para o jogo, que conhece seus componentes e sistemas. O adapter
garante o carregamento e a validação dos arquivos.
