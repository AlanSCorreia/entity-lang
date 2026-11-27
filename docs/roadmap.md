# Roadmap

## 0.1 — Fundação (concluída)

- [x] Workspace `entity-lang` + `entity-lang-bevy`.
- [x] EDL: entidades, componentes, namespaces e validação.
- [x] ESL: domínios `stats`/`visual`, seletores e cascata.
- [x] EBL: lexer, parser, AST e validação estrutural.
- [x] `SymbolCatalog` opcional.
- [x] AssetLoaders e plugin Bevy 0.20.
- [x] Exemplo Bevy carregando os três formatos.
- [x] CI local (`./tools/ci.sh`).

## 0.2 — Runtime ECS (concluída)

- [x] Interpretador de EBL com scheduler determinístico.
- [x] Disparo de eventos com prioridade/fase e resultado tipado.
- [x] Timers `every`/`after` com cancelamento por escopo de estado.
- [x] Máquina de estados com `on enter`/`on exit`.
- [x] Memória por entidade e persistência opcional.
- [x] Transações atômicas com rollback.
- [x] Orçamento de instruções por tick.
- [x] Testes de replay/determinismo.

## 0.3 — Integração Bevy de runtime (concluída)

- [x] Componente `BehaviorInstance` e sistemas de tick.
- [x] Eventos Bevy ↔ EBL.
- [x] Mapeamento de efeitos EBL para comandos/sistemas do jogo.
- [x] Catálogo de ações registrável pelo jogo.
- [x] Exemplo jogável mínimo (entidade que patrulha e reage).

## 0.4 — Ferramentas (concluída)

- [x] Formatter EDL/ESL/EBL.
- [x] Diagnósticos com spans em todos os erros.
- [x] LSP/autocomplete de `NAMESPACE::valor` (engine + CLI; transporte LSP fica como integração futura).
- [x] Trace por módulo/handler.
- [x] Perfil de custo por handler.

## 1.0 — Estabilização (concluída)

- [x] Schema versionado e política de depreciação.
- [x] Golden files e testes de compatibilidade.
- [x] Documentação de modding e sandbox.
- [x] Publicação dos crates (`entity-lang` e `entity-lang-bevy` 0.1.0 no crates.io).

## 1.1 — Contrato compartilhado EDL↔ESL (concluída)

Decisões fixadas: schema no bloco `<schema>` da raiz, `EdlDocument.schema`
público, sintaxe nova exige `version="2"` e arquivos v1 seguem válidos.

- [x] `Diagnostics` agregado em `error.rs` e faixa de versões suportadas em `version.rs`.
- [x] Módulo `schema` com `FieldType`, `FieldSchema`, `ComponentSchema` e `SchemaCatalog::from_edl`.
- [x] EDL v2: bloco `<schema>` com `<component>`/`<field>` e `EdlDocument.schema`.
- [x] Validação tipada do EDL (tipo, `min`/`max`, `required`, `default`, campo desconhecido).
- [x] `validate_esl_against`: propriedade, domínio, unidade e faixa contra o schema.
- [x] Formatter e autocomplete cientes do schema; golden files v2.
- [x] Documentar o schema em `docs/language-spec.md` e `docs/bevy-integration.md`.

## 1.2 — Composição EDL (em andamento)

- [x] `extends`/prefabs com merge determinístico e detecção de ciclo.
- [x] `<include src>` com `IncludeResolver` injetado (core sem filesystem).
- [x] Referências tipadas (`scope="entity"`) validadas após includes/extends.
- [x] Resolver de includes no adapter Bevy usando `AssetServer`.
- [ ] Testes de composição, ciclo e referência inexistente.

## 1.3 — ESL expressivo (planejada)

- [ ] ESL `@version 2` com `calc()`, `var(--x)` e `clamp()` (sem colidir com `Symbol`).
- [ ] Avaliador determinístico com detecção de ciclo e profundidade máxima.
- [ ] Custom properties e cascata de `var()`.
- [ ] `@layer` e política `@cascade strict` (opt-in).
- [ ] Valores tipados (`color`, enum, referência, range) contra o schema.
- [ ] Formatter, autocomplete e golden files para a sintaxe v2.

## 2.0 — Seletores e aplicação automática (planejada)

- [ ] `EslContext` com `EslSubject` e ancestrais; `:not`, `:is` e combinadores.
- [ ] `EslBinding` e sistema de aplicação automática no adapter Bevy.
- [ ] Trait `ComponentBinding` no registry para mapear campos EDL → componentes ECS.
- [ ] `strict` como padrão, guia de migração e schema v2 estável.

## Fora de escopo

- Compatibilidade com VML/VSS/VAI/VSL antigos.
- Semântica específica de voxel, renderer ou física.
- Um `GameRoot` onisciente no core.
