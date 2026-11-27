# Modding

Um mod do `entity-lang` é um pacote de conteúdo declarativo, não código nativo:

- **EDL** descreve entidades, classes, componentes e hierarquia;
- **ESL** descreve estilos e cascatas de `stats`/`visual`;
- **EBL** descreve comportamentos (estados, sentidos, eventos, timers e memória).

O host do jogo decide quais arquivos carregar, quais componentes existem e quais
ações/sentidos são expostos.

## Layout sugerido

```text
meu_mod/
  content.edl       # entidades e componentes
  theme.esl         # estilos
  behavior.ebl      # comportamentos
  README.md         # autoria, versão e dependências
```

Esse layout é uma convenção; o host pode usar outro manifesto ou estrutura. Use
um namespace único por mod para evitar colisões de IDs e símbolos.

## EDL

```xml
<edl version="1" namespace="meumod">
  <header>
    <meta name="title" value="Meu Mod" />
    <require namespace="core" />
  </header>
  <body>
    <entity id="guard" class="actor hostile">
      <component name="health" max="40" />
      <component name="weapon" reach="2.0" />
    </entity>
  </body>
</edl>
```

- `version` é obrigatório e deve estar na faixa suportada
  (`SUPPORTED_SCHEMA_VERSIONS`, hoje `1..=2`).
- O namespace qualifica IDs (`meumod:guard`).
- `component` é livre: o host interpreta os atributos.
- Entidades podem conter entidades filhas.
- `require` declara dependências de namespace; a resolução é do host.

Entidades podem compor templates:

```xml
<entity id="base_guard" prefab="true" class="actor">
  <component name="health" max="100" />
</entity>
<entity id="elite_guard" extends="base_guard" class="elite">
  <component name="health" current="80" />
</entity>
```

`extends` aceita id local ou qualificado; classes são unidas, atributos do filho
sobrescrevem o pai e componentes são mesclados por nome. Ciclos e referências
ausentes falham com `Diagnostic`.

Arquivos podem compor outros com `<include src="...">` no topo do documento.
O host injeta um `IncludeResolver` em `parse_edl_with_includes`; o core não lê
arquivos diretamente. Campos `type="string" scope="entity"` referenciam outras
entidades e são validados só depois da composição completa.

Com `version="2"`, um bloco `<schema>` opcional declara tipos e limites:

```xml
<edl version="2" namespace="meumod">
  <schema>
    <component name="health">
      <field name="max" type="int" min="0" max="100" required="true" />
    </component>
  </schema>
  <body>
    <entity id="guard"><component name="health" max="40" /></entity>
  </body>
</edl>
```

Tipos aceitos: `bool`, `int`/`integer`, `float`, `color` e `string`. O bloco
`<schema>` só é válido em v2; arquivos v1 seguem funcionando. Instâncias de
componentes declarados passam a ser validadas (tipo, `min`/`max`, `required` e
campos desconhecidos), e `default` é checado contra o tipo na declaração.

## ESL

```css
@version 1;

@domain stats;

entity.actor {
  health: 100;
  speed: 4.5 units/s;
}

entity.actor:burning {
  health: *0.5;
}

#meumod::guard {
  health: +20;
}

@domain visual;

entity.actor {
  tint: "#ffcc00";
}
```

- `@version` é opcional; sem ele, assume a versão atual.
- `stats` resolve `(base + soma(adds)) * produto(multipliers)`.
- `visual` não aceita `+`/`*`; vence o seletor mais específico.
- IDs qualificados usam `#namespace::id`.
- Com um `SchemaCatalog` (de um EDL v2), `validate_esl_against` verifica
  propriedade, domínio, unidade e faixa de cada declaração.

## EBL

```text
module guard {
  version 1;

  memory {
    last_seen: Position?
  }

  sense sight(range: 12.0 blocks, fov: 120deg)

  state patrol (default) {
    when sight.sees(player) -> combat
    every 2.0s { wander(around: spawn, radius: 4.0 blocks) }
  }

  state combat {
    on enter { last_seen = player.position }
    when target? and target.distance <= self.weapon_reach {
      attack(target)
    } else when target? {
      chase(target, speed: 1.2 blocks/s)
    }
    after 5.0s when not sight.sees(player) -> search
  }

  state search {
    after 8.0s -> patrol
  }
}
```

- `version` é opcional; sem ele, assume a versão atual.
- `memory`, `sense`, `state`, `on`, `every` e `after` são declarados no módulo.
- `when`/`else when` escolhem transições; `on enter`/`on exit` executam ao
  entrar/sair do estado.
- `NAMESPACE::valor` é validado pelo `SymbolCatalog` do host, quando fornecido.
- `transaction` faz rollback de memória/comandos em erro de host; mutações
  diretas feitas pela bridge não são revertidas.

## Carregando no host

Passos recomendados:

1. Ler cada arquivo com limite de tamanho.
2. Parsear com `parse_edl`, `parse_esl` e `parse_ebl`; trate `Diagnostic`.
3. Validar símbolos com um `SymbolCatalog` fechado quando possível.
4. Resolver `require`/referências entre arquivos no host.
5. Criar `Runtime`/`Instance` e conectar um `BehaviorHost`.
6. Aplicar comandos/eventos somente depois do tick bem-sucedido.

```rust
use entity_lang::{parse_ebl, SymbolCatalog, EntityId};
use entity_lang::runtime::{Runtime, TickConfig};

let module = parse_ebl(source)?;
let mut catalog = SymbolCatalog::new();
catalog.register_values("STATUS", ["shielded", "stunned"]);
entity_lang::validate_ebl(&module, &catalog)?;

let runtime = Runtime::new(TickConfig::default());
let mut instance = runtime.spawn(&module, EntityId(1), &mut host)?;
let report = runtime.tick(&mut instance, &mut host)?;
for command in report.commands {
    // apply() é um método do host, não parte de BehaviorHost.
    host.apply(command);
}
```

No Bevy, os assets são carregados por `EntityLanguagePlugin`; o comportamento
usa `BehaviorPlugin`, `BehaviorBridge`, `BehaviorEffectPlugin` e, opcionalmente,
`BehaviorActionCatalog`. Veja
[`bevy-integration.md`](bevy-integration.md).

## Compatibilidade

- `SCHEMA_VERSION` (default de arquivos sem cabeçalho) é `2`; a faixa aceita é
  `1..=2`.
- EDL exige cabeçalho; `<schema>` exige `version="2"`. ESL/EBL aceitam ausência
  de cabeçalho como versão 2; use `@version 1;`/`version 1;` para o contrato
  legado.
- Versões fora de `SUPPORTED_SCHEMA_VERSIONS` são rejeitadas com `Diagnostic` e
  span.
- A política completa está em [`versioning.md`](versioning.md) e o guia de
  migração em [`migration-esl-v2.md`](migration-esl-v2.md).
- Fixtures canônicas e atualização de goldens estão em
  [`golden-tests.md`](golden-tests.md).

## Ferramentas

- `entity-lang-fmt`: formata EDL/ESL/EBL e valida antes/depois.
- `entity-lang-complete`: autocomplete de `NAMESPACE::valor`.
- Docs: [`language-spec.md`](language-spec.md), [`runtime.md`](runtime.md),
  [`formatter.md`](formatter.md), [`completion.md`](completion.md).

## Segurança

O núcleo não é um sandbox de sistema operacional. A fronteira de segurança é o
host: todas as leituras e ações passam por `BehaviorHost`/`BehaviorBridge`. Leia
o checklist em [`sandbox.md`](sandbox.md) antes de carregar conteúdo de
terceiros.
