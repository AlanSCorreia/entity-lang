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

## 1.2 — Composição EDL (concluída)

- [x] `extends`/prefabs com merge determinístico e detecção de ciclo.
- [x] `<include src>` com `IncludeResolver` injetado (core sem filesystem).
- [x] Referências tipadas (`scope="entity"`) validadas após includes/extends.
- [x] Resolver de includes no adapter Bevy usando `AssetServer`.
- [x] Testes de composição, ciclo e referência inexistente.

## 1.3 — ESL expressivo (concluída)

- [x] ESL `@version 2` com `calc()`, `var(--x)` e `clamp()` (sem colidir com `Symbol`).
- [x] Avaliador determinístico com detecção de ciclo e profundidade máxima.
- [x] Custom properties e cascata de `var()`.
- [x] `@layer` e política `@cascade strict` (opt-in).
- [x] Valores tipados (`color`, enum, referência, range) contra o schema.
- [x] Formatter, autocomplete e golden files para a sintaxe v2.

## 2.0 — Seletores e aplicação automática (concluída)

- [x] `EslContext` com `EslSubject` e ancestrais; `:not`, `:is` e combinadores.
- [x] `EslBinding` e sistema de aplicação automática no adapter Bevy.
- [x] Trait `ComponentBinding` no registry para mapear campos EDL → componentes ECS.
- [x] `strict` como padrão, guia de migração e schema v2 estável.

## 2.1 — Generalização ECS (planejada)

Quebra de API planejada: domínios e instância mudam de forma. Arquivos v1/v2
continuam válidos; a quebra é de API Rust e de configuração do host.

- [ ] ESL: `EslDomain` arbitrário (string/newtype) validado contra o schema, com `resolve(domain, property, ctx)` única guiada por `FieldType`.
- [ ] Migrar `stats`/`visual` para domínios declarados no schema, mantendo aliases de compatibilidade.
- [ ] EDL: componente tipado de verdade (campos com tipo) e acesso `health.max` sem conversão string no host.
- [ ] Prefabs parametrizados: spawn com overrides por instância, além do `extends` estático.
- [ ] Múltiplos módulos por entidade (`BehaviorSet`) com ordem/prioridade explícita.
- [ ] Seletores ECS: presença de componente (`:has(...)`) e seleção por tipo, não só classe/atributo.
- [ ] Queries: `QueryRequest` tipado no host (`with`/`without`/filtro/limite), exposto ao EBL como funções; sem SQL nem DSL separada.
- [ ] Protótipo de `QueryRequest` no adapter Bevy com ordem determinística.
- [ ] Se a sintaxe se repetir, reutilizar a gramática de seletores ESL (`entities(entity.enemy[health > 0])`), não criar linguagem nova.
- [ ] Documentar o contrato de query no host em `docs/runtime.md`.
- [ ] Generalizar `sense` para providers/queries nomeados, ou mover para feature opcional.
- [ ] Eventos e comandos tipados/handles, sem depender de strings para componentes.
- [ ] Tirar `Color` do core (schema/ESL) para um tipo/extensão de domínio.
- [ ] Revisar `TickConfig`: integração por frame e por tick fixo sem assumir segundos.
- [ ] Avaliar paralelização por instância (runtime sem estado global) e custo/benefício.
- [ ] Documentar EDL como catálogo de prefabs (não ECS vivo) e o contrato de mapeamento para ECS.
- [ ] Guia de migração 2.0 → 2.1 e golden files.

## Fora de escopo

- Compatibilidade com VML/VSS/VAI/VSL antigos.
- Semântica específica de voxel, renderer ou física.
- Um `GameRoot` onisciente no core.
- Linguagem de query SQL-like ou DSL separada para o EBL.
