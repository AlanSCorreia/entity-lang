# Especificação das linguagens

Contrato V2. O projeto não lê VML/VSS/VAI/VSL antigos.

## EDL — Entity Definition Language

### Documento

```xml
<edl version="1" namespace="core">
  <header>
    <meta name="title" value="Exemplo" />
    <require namespace="base" />
  </header>
  <body>
    <entity id="player" class="actor player">
      <component name="health" max="100" />
      <component name="inventory" slots="6" />
    </entity>
  </body>
</edl>
```

- A raiz é `<edl version="1" namespace="...">`.
- `namespace` qualifica IDs (`core:player`); quando omitido, usa `core`.
- `header` é opcional; `meta` e `require` vivem nele.
- `body` contém `entity`.
- `entity` exige `id`; `class` é uma lista separada por espaços.
- `component` exige `name`; os demais atributos são livres para o jogo.
- Entidades podem conter entidades filhas (hierarquia).
- IDs normalizam `namespace::id` para `namespace:id`; IDs já qualificados são preservados.
- IDs e componentes duplicados são erro.

## ESL — Entity Style Language

### Domínios

```css
@domain stats;

entity.actor { health: 100; speed: 4.5 units/s; }
entity.actor:burning { health: *0.5; speed: +1.0; }

@domain visual;

entity.actor { tint: "#ffcc00"; }
#core::player { tint: "#00ff00"; }
```

- Regras só podem aparecer depois de um `@domain`.
- Domínios aceitos: `stats` e `visual`.
- `stats` resolve números por `(base + soma(adds)) * produto(multiplies)`.
- `visual` não aceita `+` nem `*`; o maior seletor vence e empates usam a última declaração.
- Seletores: `tag`, `.class`, `#id`, `:state`, `[chave]`, `[chave=valor]`, `[chave>=valor]`.
- IDs qualificados usam `#namespace::id` no seletor.
- Valores: número, número com unidade (`4.5 units/s`), porcentagem, booleano, string e símbolo.

## EBL — Entity Behavior Language

### Módulo

```text
module bandit {
  memory {
    last_seen: Position?
    alert: u8 = 0
  }

  sense sight(range: 20.0 blocks, fov: 120deg)

  state patrol (default) {
    when sight.sees(player) -> combat
    every 1.0s { wander(around: spawn, radius: 12.0 blocks) }
  }

  state combat {
    on enter { last_seen = player.position }
    when target? and target.distance <= self.weapon_reach {
      attack(target)
    } else when target? {
      chase(target, speed: 1.15 blocks/s)
    }
    after 5.0s when not sight.sees(player) -> search
  }
}
```

### Itens de módulo

- `memory { campo: Tipo [= expr] }`
- `sense nome(param: valor, ...)`
- `state nome [(default)] { ... }`
- `on evento(params) [when guarda] [priority: high|normal|low|N] [phase: pre|post] [-> Tipo] { ... }`
- `every duração [when guarda] { ... }`
- `after duração [when guarda] (-> state | { ... })`

### Itens de estado

- `on enter { ... }` / `on exit { ... }`
- `when guarda -> state`
- `when guarda { ... }`
- `else when guarda { ... }`
- `every duração [when guarda] { ... }`
- `after duração [when guarda] (-> state | { ... })`

### Statements

- `let nome = expr [else { ... }]`
- `return [expr]`
- `if expr { ... } [else { ... }]`
- `for item in expr { ... }`
- `transaction [when guarda] { ... } [else { ... }]`
- atribuição `alvo = expr`
- chamada/expressão

### Expressões

- literais numéricos com unidade opcional (`20.0 blocks`, `1.0s`, `25%`, `120deg`)
- string, booleano, identificador, `self`
- símbolo `NAMESPACE::valor` ou `NAMESPACE::custom("mod:valor")`
- membro `a.b`, opcional `a?`, chamada `f(x, nome: y)`
- `+ - * / %`, comparações, `and`/`or`/`not`, `&&`/`||`/`!`

### Validação

- Um módulo com states exige exatamente um `state (default)`.
- Nomes de state, memória e sense não podem repetir.
- Transições `-> state` precisam apontar para um state declarado.
- Durações devem ser finitas e positivas; unidades aceitas: `ticks`, `s`, `ms`.
- Símbolos podem ser validados por `SymbolCatalog`; sem catálogo, qualquer namespace é aceito.

## Runtime

Esta versão entrega AST e validação. O runtime de comportamento (disparo de eventos,
timers, transações e efeitos) é responsabilidade do jogo ou de uma versão futura do
crate.
