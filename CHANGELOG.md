# Changelog

## Não lançado

- ESL v2 (`@version 2`) passa a reconhecer `calc()`, `clamp()` e `var(--x)` como
  `EslValue::Expression` em vez de `EslValue::Symbol`. Consumidores que já
  usavam `@version 2` e dependiam de `as_str`/`resolve_symbol` para essas formas
  precisam tratar a nova variante. Arquivos v1 e sem cabeçalho não mudam.
- Até a cascata de custom properties ser integrada, `validate_esl_against`
  rejeita expressões com diagnóstico explícito.
- ESL v2 ganha `EslEvaluator`: avalia `calc()`/`clamp()`/`var()` com mapa
  determinístico de custom properties, limite de profundidade e detecção de
  ciclo. A cascata de custom properties ainda não está integrada.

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
