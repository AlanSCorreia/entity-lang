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

- A raiz é `<edl version="1" namespace="...">` (ou `version="2"` para usar
  `<schema>`).
- `version` é obrigatório e deve estar em `SUPPORTED_SCHEMA_VERSIONS`
  (`1..=2`). Arquivos v1 continuam válidos; sintaxe nova exige `version="2"`.
- `namespace` qualifica IDs (`core:player`); quando omitido, usa `core`.
- `header` é opcional; `meta` e `require` vivem nele.
- `body` contém `entity`.
- `entity` exige `id`; `class` é uma lista separada por espaços.
- `component` exige `name`; os demais atributos são livres para o jogo.
- Entidades podem conter entidades filhas (hierarquia).
- IDs normalizam `namespace::id` para `namespace:id`; IDs já qualificados são preservados.
- IDs e componentes duplicados são erro.

### Composição (`extends`/prefabs)

```xml
<edl version="1" namespace="core">
  <body>
    <entity id="base_guard" prefab="true" class="actor">
      <component name="health" max="100" />
      <component name="weapon" reach="2.0" />
    </entity>
    <entity id="elite_guard" extends="base_guard" class="elite">
      <component name="health" current="80" />
    </entity>
  </body>
</edl>
```

- `extends` referencia um id local ou qualificado (`core::base_guard`);
  `prefab="true"` marca um template.
- Classes são unidas: primeiro as do pai, depois as do filho, sem duplicatas.
- Atributos da entidade são herdados e sobrescritos pelo filho.
- Componentes são mesclados por nome: atributos do pai + filho, com o filho
  sobrescrevendo; componentes novos entram depois dos herdados.
- Filhos aninhados **não** são herdados; `prefab` também não é herdado.
- `EdlDocument::prefabs`/`spawnable_entities` filtram templates; os iteradores
  são achatados e incluem entidades aninhadas.
- Qualquer entidade pode ser estendida, não apenas `prefab="true"`.
- Prefabs podem omitir `required` do schema; entidades concretas que os
  estendem são validadas normalmente.
- `extends` ausente ou ciclo retorna `Diagnostic` com span; a resolução é
  determinística (`BTreeMap`).
- `extends` e `prefab` são atributos reservados e funcionam em v1 e v2.

### Includes

```xml
<edl version="1" namespace="core">
  <include src="base.edl" />
  <body>
    <entity id="player" extends="base::guard" />
  </body>
</edl>
```

- `<include src="...">` é um nó da raiz, sem filhos; `src` é obrigatório.
- O core não acessa filesystem: a resolução é injetada via `IncludeResolver`
  com `parse_edl_with_includes` ou `EdlDocument::resolve_includes`.
- Conteúdo incluído vem antes do local: entidades, `meta` e `requires`
  (deduplicados). Definições locais de schema sobrescrevem as incluídas.
- Includes são processados na ordem de declaração, tanto na raiz quanto dentro de
  cada arquivo incluído; em `requires` duplicados, a primeira ocorrência vence.
- Cada `src` é expandido uma vez; includes em diamante não duplicam entidades.
- Includes aninhados são resolvidos recursivamente; ciclos retornam
  `Diagnostic` com span.
- O documento incluído deve usar a mesma versão do documento que o inclui.
- `parse_edl` preserva os includes em `EdlDocument.includes` sem expandi-los;
  use a variante com resolver para composição e validação completa.
- `parse_edl_unresolved` expõe o estágio bruto: preserva `<include>` e
  `extends` sem resolvê-los, para hosts que precisam inspecionar/pré-carregar a
  árvore antes da composição.
- No adapter Bevy, `src` é resolvido relativo ao arquivo que declara o include
  (inclusive em includes aninhados) e cada arquivo incluído vira dependência do
  loader, participando de hot reload e `LoadedWithDependencies`.
- Por segurança, o adapter recusa `..` que escape da raiz de assets e
  `src` que troque de asset source (`outro://...`).
- `extends` relativo dentro de um arquivo incluído usa o namespace desse
  arquivo; referências entre arquivos funcionam após a expansão.
- Campos com `scope="entity"` são validados depois de includes/`extends`, contra
  todas as entidades do documento composto.

### Schema explícito (v2)

```xml
<edl version="2" namespace="core">
  <schema>
    <component name="health">
      <field name="max" type="int" min="0" max="100" required="true" default="100" />
      <field name="speed" type="float" min="0" unit="units/s" />
      <field name="alive" type="bool" />
      <field name="tint" type="color" />
      <field name="label" type="string" />
      <field name="mode" type="enum" values="idle, patrol, combat" />
      <field name="target" type="string" scope="entity" />
    </component>
  </schema>
  <body>
    <!-- entidades -->
  </body>
</edl>
```

- `<schema>` é opcional, no máximo um, e só é aceito com `version="2"`.
- A ordem de `<schema>` entre os filhos da raiz é livre; o formatter não
  reordena declarações.
- `<component name="...">` declara um componente; nomes são únicos.
- `<field>` exige `name` e `type`; nomes são únicos dentro do componente.
- Tipos: `bool`, `int` (ou `integer`), `float`, `color`, `enum` e `string`.
- `enum` exige `values="a,b,c"` (separado por vírgulas, sem entradas vazias ou
  duplicadas; espaços nas pontas são removidos, não há escape e a comparação é
  case-sensitive); `values` não é aceito em outros tipos.
- `min`/`max` só valem para `int`/`float`, com `min <= max`; em `int` os
  limites devem ser inteiros.
- `unit="..."` só vale para `int`/`float` e descreve a unidade esperada pelo
  ESL (`units/s`, `blocks`, ...).
- `scope="entity"` só vale com `type="string"`: o valor é um id de entidade
  local ou qualificado, validado contra o documento composto (após includes e
  `extends`). Referências relativas usam o namespace da entidade dona.
- `required="true|false"` (default `false`); `default` guarda o valor bruto.
- `required` controla a presença na instância e pode coexistir com `default`.
- `default` é validado contra o tipo e os limites na declaração; ele não é
  injetado nas instâncias automaticamente.
- Instâncias de componentes declarados são validadas: tipos, `min`/`max`,
  `required` e campos desconhecidos. Componentes não declarados no schema não
  passam por validação tipada.
- Atributos desconhecidos em `<schema>`/`<component>`/`<field>` e tags fora do
  formato são erro.
- `EdlDocument.schema` expõe `Option<SchemaCatalog>`; quando presente,
  `SchemaCatalog::from_edl` o devolve sem inferência. O carregamento Bevy e um
  exemplo de validação ESL estão em
  [`bevy-integration.md`](bevy-integration.md#schema-de-componentes-edl-v2).

### Schema em runtime

`SchemaCatalog::from_edl` devolve o `<schema>` explícito quando existe. Sem ele,
infere componentes e campos a partir das instâncias do EDL v1: `FieldType`
(`Bool`, `Integer`, `Float`, `Color`, `Enum`, `String`), `required` (campo
presente em todas as instâncias), `min`/`max` observados para campos numéricos e
conflitos resolvidos para `Float` (numéricos) ou `String`. Enums nunca são
inferidos; a inferência é o fallback do EDL v1.

## ESL — Entity Style Language

### Domínios

```css
@version 2;

@domain stats;

entity.actor { health: 100; speed: 4.5 units/s; }
entity.actor:burning { health: *0.5; speed: +1.0; }

@domain visual;

entity.actor { tint: "#ffcc00"; }
#core::player { tint: "#00ff00"; }
```

- `@version 2;` é opcional; sem cabeçalho, o documento assume a versão atual
  (`2`). Use `@version 1;` para a gramática legada.
- Regras só podem aparecer depois de um `@domain`.
- Domínios aceitos: `stats` e `visual`.
- `stats` resolve números por `(base + soma(adds)) * produto(multiplies)`.
- `visual` não aceita `+` nem `*`; o maior seletor vence e empates seguem a
  política de cascata (`strict` por padrão, veja abaixo).
- Seletores: `tag`, `.class`, `#id`, `:state`, `[chave]`, `[chave=valor]`, `[chave>=valor]`.
- IDs qualificados usam `#namespace::id` no seletor.
- Combinadores: descendente (espaço) e filho (`>`). `+` e `~` são rejeitados.
- `:not(lista)` e `:is(lista)` aceitam seletores complexos separados por vírgula:
  `:is` casa se qualquer argumento casar; `:not` casa se nenhum casar.
- `EslContext` carrega um `EslSubject` e `ancestors` ordenados do pai mais próximo
  para a raiz. Seletores simples continuam funcionando sem ancestrais.
- Especificidade: tag `1`, id `100`, classe/estado/atributo `10`; `:not`/`:is`
  somam a maior especificidade entre os argumentos (como em CSS).
- Valores: número, número com unidade (`4.5 units/s`), porcentagem, booleano, string e símbolo.

### Layers e cascata strict (ESL v2)

A versão 2 é o default e habilita layers e `strict`. Para voltar ao
last-wins use `@cascade default;`:

```css
@version 2;
@cascade default;

@layer base;
@domain stats;
entity { health: 100; }
#core::player { health: 120; }

@layer theme;
entity.actor { health: 140; }
```

- `@layer nome;` declara/ativa uma layer para as regras seguintes. A layer ativa
  persiste entre `@domain` até outro `@layer`.
- A ordem das layers é a ordem de primeira declaração. Layers posteriores têm
  prioridade maior; regras sem layer têm prioridade máxima (como em CSS).
- A prioridade efetiva é `(layer, especificidade)`. Em empate, o default v2 é
  `@cascade strict`: o empate vira `EslEvalError::AmbiguousCascade` nas APIs
  `try_*`. `@cascade default;` restaura last-wins; v1 sempre usa last-wins.
  Duplicatas idênticas também contam como ambiguidade em strict; só
  modificadores `+`/`*` ficam fora da contagem.
- Modificadores `+`/`*` de `stats` continuam acumulando entre regras
  correspondentes, independentemente da layer.
- `@layer` exige `@version 2`. `@cascade strict` também exige v2; em v1,
  `@cascade default;` é aceito como no-op (v1 já usa last-wins). `@cascade` deve
  vir antes da primeira regra (pode aparecer depois de `@domain` sem regras).
  Nomes de layer usam letras, dígitos, `_` e `-` (sem começar com dígito) e uma
  diretiva declara uma layer por vez.
- `custom_properties` é a visão infalível e ignora ambiguidades strict; use
  `try_custom_properties` para observá-las. `try_resolve_number`/
  `try_resolve_visual` também falham em strict quando qualquer custom property
  correspondente é ambígua, mesmo que a propriedade pedida não a referencie.
  `resolve_number`/`resolve_visual` caem no fallback documentado.

### Expressões (ESL v2)

Expressões são o default da versão 2. Com `@version 1;`, o mesmo texto continua
sendo um símbolo:

```css
@version 2;

@domain stats;
entity.actor {
  health: calc(100% - 10%);
  speed: calc(4.5 units/s + 2 units/s);
  shield: clamp(0, var(--shield), 100);
}

@domain visual;
entity.actor {
  --accent: "#ffcc00";
  tint: var(--accent);
  scale: calc(var(--scale) * 1.2);
}
```

- `calc(expr)` aceita `+`, `-`, `*`, `/`, parênteses, sinais unários e números
  com `%` ou unidade. Divisão por zero e ciclos ficam para o avaliador.
- `clamp(min, valor, max)` exige exatamente três expressões.
- `var(--nome)` referencia uma custom property; o nome deve começar com `--` e
  não pode começar com dígito. Fallback (`var(--x, 10)`) ainda não é aceito.
- `calc`, `clamp` e `var` só são reservados na forma de chamada (`nome(...)`).
  `calc` sozinho, `"calc(1)"` e funções desconhecidas continuam símbolos/strings.
- Sinais unários antes de funções (`-var(--x)`) só são aceitos dentro de
  `calc()`/`clamp()`; no topo, a forma sem espaços continua símbolo.
- Unidades compostas com `/` (ex.: `units/s`) são preservadas; um `/` seguido de
  dígito é divisão (`10px/2`). Notação científica não é reconhecida: `1e3` é
  lido como `1` com unidade `e3`.
- Em `@version 1;` explícito, `calc(...)`, `clamp(...)` e `var(...)` permanecem
  `EslValue::Symbol`; arquivos v1 continuam com o comportamento antigo.
- No AST, as expressões são `EslValue::Expression(EslExpression)`, com
  `EslExpression::{Number, Percentage, Unit, Var, Calc, Clamp, Binary, Unary}`.
- Declarações de custom property (`--accent: ...;`) são propriedades comuns do
  ponto de vista sintático; a cascata e a avaliação de `var()` estão descritas
  abaixo. `validate_esl_against` avalia expressões constantes e
  `validate_esl_against_context` resolve custom properties antes de validar.

### Avaliação (ESL v2)

`EslEvaluator::new(&variables)` avalia uma `EslExpression` sobre um
`BTreeMap<String, EslValue>` de custom properties. `variables` pode conter
valores concretos ou outras expressões; o avaliador:

- Resolve `var()` com detecção de ciclo (`EslEvalError::Cycle` carrega a cadeia,
  ex.: `--a -> --b -> --a`).
- Limita a profundidade do caminho atual a `ESL_DEFAULT_MAX_DEPTH` (64) por
  padrão; `with_max_depth(n)` substitui o limite e `DepthExceeded` reporta o
  valor configurado.
- Avalia na ordem da árvore, sem `HashMap`, RNG ou relógio.
- Soma/subtrai apenas tipos iguais: número com número, porcentagem com
  porcentagem e unidade com a mesma unidade.
- Multiplica/divide por número preservando a unidade; unidade dividida pela
  mesma unidade vira número. Multiplicar duas unidades ou duas porcentagens é
  erro.
- `clamp(min, valor, max)` exige os três argumentos do mesmo tipo/unidade e
  segue CSS: `max(min, min(valor, max))`. Se `min > max`, o limite inferior
  vence; zeros negativos são normalizados para `0.0`.
- Retorna `DivisionByZero`, `NonFinite` e `NotNumeric`/`IncompatibleOperands`
  para operandos inválidos.
- Pode devolver valores não numéricos quando `var()` aponta para string, bool
  ou símbolo; operações aritméticas com esses valores falham.

A escolha de qual declaração de custom property vence para um sujeito é feita
por `EslStylesheet::custom_properties(context)`:

```css
@version 2;

@domain stats;
entity { --base: 10; }
entity.actor { --base: 20; }
entity.actor.hero { --base: 40; }

@domain visual;
entity.actor {
  --scale: 1.5;
  tint: var(--accent);
}
entity { --accent: "#ffcc00"; }
```

- Custom properties **não são escopadas por domínio**: declarações de `stats` e
  `visual` participam da mesma cascata.
- Vence a maior especificidade do seletor; em empate, a política de cascata
  decide: `strict` (default v2) reporta ambiguidade; last-wins usa a última
  declaração na ordem do documento.
- `custom_properties` retorna um `BTreeMap<String, EslValue>` determinístico com
  os valores crus (expressões incluídas); `var()` é resolvido sob demanda pelo
  avaliador, com detecção de ciclo e profundidade.
- `try_resolve_number` e `try_resolve_visual` avaliam expressões/custom
  properties e retornam `EslEvalError`. As variantes infalíveis
  (`resolve_number`/`resolve_visual`) usam `default_base`/`None` quando a
  avaliação falha, preservando a API anterior.
- Erros de declarações que não podem mais vencer a cascata são ignorados; só a
  avaliação de candidatos vencedores pode retornar erro. Em `stats`, valores não
  numéricos (string/símbolo/bool) não substituem a base numérica.
- Custom properties com modificador (`--x: +2` ou `--x: *2`) não são valores
  avaliáveis; referenciá-las com `var()` retorna `InvalidVariable`.
- `resolve_symbol` também enxerga `var()` resolvido para string.
- `validate_esl_against` ignora declarações `--nome`; expressões continuam
  rejeitadas até a validação tipada contra schema.

### Validação contra schema

`validate_esl_against(stylesheet, schema)` valida estaticamente as declarações
contra um `SchemaCatalog`:

- Expressões constantes (`calc`/`clamp`) são avaliadas antes da checagem.
  Em `visual`, valores dependentes de `var()` sem contexto são adiados; em
  `stats` eles são erro, porque o valor precisa ser comprovadamente numérico.
- `validate_esl_against_context(stylesheet, schema, context)` resolve as custom
  properties do sujeito e valida o valor final; `var()` ausente vira erro.
- A propriedade é resolvida pelo nome em todos os componentes; a declaração é
  aceita se ao menos um campo correspondente a aceitar.
- `stats` só aceita campos numéricos; `visual` aceita qualquer tipo.
- Modificadores `+`/`*` só valem em `stats`.
- Valores numéricos respeitam `unit` e `min`/`max` do campo; percentuais são
  comparados como proporções (`50%` → `0.5`) e não exigem unidade.
- `int` exige valor inteiro para bases numéricas. Números ESL são `f32`, então
  inteiros acima de `2^24` podem perder precisão antes da checagem.
- `color` exige hexadecimal válido; `enum` exige um dos valores declarados.
- Campos `type="string" scope="entity"` exigem referência não vazia, sem
  espaços ou caracteres de bloco; a existência da entidade é validada no EDL.
- Propriedades ausentes do schema são erro; declarações `--nome` são ignoradas.

## EBL — Entity Behavior Language

### Módulo

```text
module bandit {
  version 1;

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

- `version 1;` opcional, antes dos demais itens; sem cabeçalho, assume a versão
  atual.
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

A versão atual inclui o módulo `entity_lang::runtime`, um interpretador EBL
determinístico e independente de engine:

- ticks inteiros; `s`/`ms` são convertidos para ticks com `ceil`;
- scheduler em ordem de declaração, com eventos `pre`/`post` e prioridade;
- máquina de estados com `on enter`/`on exit`;
- timers `every`/`after` escopados ao state;
- memória por instância e hook de persistência (`memory`/`restore_memory`);
- transações com rollback em `HostError`;
- orçamento de instruções por tick;
- comandos (`Action`, `Set`, `Emit`) aplicados pelo host depois do commit.

Sem `phase`, um handler de evento roda em `pre`. `every` dispara no máximo uma vez
por tick; `after` com guard falso continua vencido e tenta de novo. Uma transição
interrompe os itens restantes do state e os timers de módulo do tick; o novo state
começa a ser avaliado no tick seguinte. Em erro, o tick inteiro é revertido.

O contrato completo de `BehaviorHost`, ordem do tick, transações e limitações está
em [`runtime.md`](runtime.md).

## Diagnósticos

Parsers e validadores retornam `Diagnostic { kind, message, span }`. O `Span`
contém o intervalo de bytes e a linha/coluna 1-based do início.

- EDL aponta a tag, atributo ou entidade que falhou.
- ESL aponta o seletor, a regra ou a declaração específica.
- EBL aponta o token, statement, state ou timer que falhou.
- Erros de validação de símbolos usam o statement que contém o símbolo.
- O runtime usa `RuntimeError` com `Span` para host/type/budget; `InvalidModule`
  carrega `Option<Span>` quando há um ponto de origem.
- O formatter e a CLI propagam o diagnóstico no formato
  `caminho: linha:coluna: mensagem`.
