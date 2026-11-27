# Changelog

## 0.2.0 — 2026-11-27

Primeira versão com o schema `2` como padrão estável: EDL v2 (schema tipado,
composição), ESL v2 (expressões, camadas, cascata estrita) e aplicação
automática no Bevy. Arquivos v1 continuam válidos.

- `format_edl` valida apenas sintaxe e estrutura: não resolve `extends` nem
  `<include>`, permitindo formatar arquivos que dependem de outro arquivo.
- Diagnóstico de campo `required` herdado aponta para a entidade concreta, não
  para o prefab.
- `SchemaCompletion` ganha `component: Option<String>`, indicando o componente
  que declara a propriedade.
- Completions EDL toleram atributos malformados antes do `name` e não dividem
  nomes de atributo em `/`.
- Limitações aceitas e dívidas de API documentadas em `docs/known-limitations.md`.

- ESL v2 (`@version 2`) passa a reconhecer `calc()`, `clamp()` e `var(--x)` como
  `EslValue::Expression` em vez de `EslValue::Symbol`. Consumidores que já
  usavam `@version 2` e dependiam de `as_str`/`resolve_symbol` para essas formas
  precisam tratar a nova variante. Arquivos v1 e sem cabeçalho não mudam.
- `validate_esl_against` continua rejeitando expressões até a validação tipada
  contra schema (declarações de custom property são ignoradas).
- ESL v2 ganha `EslEvaluator`: avalia `calc()`/`clamp()`/`var()` com mapa
  determinístico de custom properties, limite de profundidade e detecção de
  ciclo.
- Cascata de custom properties (`--nome`) por especificidade/ordem, integrada a
  `resolve_number`/`resolve_visual` (e variantes `try_*`) e `resolve_symbol`.
  `validate_esl_against` ignora declarações de custom property.
- ESL v2 ganha `@layer nome;` (ordem declarada, layers posteriores acima das
  anteriores, regras sem layer no topo) e `@cascade strict;` opt-in, que reporta
  empates de layer/especificidade como `AmbiguousCascade` nas APIs `try_*`.
- Schema EDL v2 aceita `type="enum" values="a,b,c"`. A validação ESL agora
  avalia expressões constantes, resolve custom properties com
  `validate_esl_against_context` e checa cor, enum, referência de entidade e
  faixa antes de aceitar a declaração.
- Autocomplete ESL v2 (`esl_completions`): custom properties dentro de
  `var(--...)`, `strict` em `@cascade` e valores de enum do schema; a CLI usa
  esse caminho para `.esl`, inclusive sem `--schema`.
- Novo golden `esl_v2.esl` cobre `@cascade strict`, `@layer`, custom properties e
  expressões; formatter permanece idempotente.
- Seletores ganham combinadores descendente/`>` e pseudo-classes `:not`/`:is`
  com seletores complexos. `EslContext` agora carrega `EslSubject` e ancestrais
  (quebra de API: atualize construções por literal para `EslContext::from_parts`
  ou `EslContext::with_ancestors`). `EslSelector` passa a ser uma lista de
  compostos com combinadores.
- `EslBinding`/`EslResolved` no adapter Bevy: resolução automática da cascata
  por entidade, usando `ChildOf` como ancestrais (gaps para entidades sem
  binding), recalculando em mudanças de binding/asset/hierarquia e limpando o
  resultado quando binding/asset somem. `EslResolveSet` permite ordenar sistemas
  que leem o resultado.
- `ComponentBinding`/`ComponentBindingRegistry`: mapeamento determinístico de
  campos resolvidos para componentes ECS, aplicado em `EslApplySet` após
  `EslResolveSet`, com revisão para forçar reaplicação.
- `SCHEMA_VERSION` passa a `2` (default estável). ESL v2 usa `strict` como
  política de cascata padrão; `@cascade default;` restaura last-wins (aceito
  também em v1 como no-op). Arquivos headerless que precisam da gramática antiga
  devem declarar `@version 1;`. `EslCascadePolicy::Default` foi renomeado para
  `EslCascadePolicy::LastWins`. Guia em `docs/migration-esl-v2.md`.
- AST: `EslRule` ganha `layer` e `EslStylesheet` ganha `layers`/`cascade`;
  `EslCascadePolicy` é exportado. Consumidores que constroem essas structs por
  literal precisam preencher os novos campos.

## 0.1.0 — 2026-11-26

Primeira versão publicável.

- EDL, ESL e EBL: parsers, AST, spans, validação e versionamento de schema.
- Runtime EBL determinístico: scheduler, estados, timers, eventos, memória,
  transações, orçamento, trace e perfil por handler.
- Adapter Bevy 0.20: asset loaders, plugin, `BehaviorInstance`, tick, eventos,
  bridge de host, mapeamento de efeitos e catálogo de ações.
- Ferramentas: formatter, autocomplete de `NAMESPACE::valor`, diagnósticos com
  spans, golden files e CI local.
- Exemplos Bevy: `load_assets` e `patrol`.
