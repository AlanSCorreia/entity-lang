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

## 1.0 — Estabilização (em andamento)

- [x] Schema versionado e política de depreciação.
- [x] Golden files e testes de compatibilidade.
- [x] Documentação de modding e sandbox.
- [ ] Publicação dos crates (metadados e dry-run do core prontos; upload real pendente de credenciais/crates.io).

## Fora de escopo

- Compatibilidade com VML/VSS/VAI/VSL antigos.
- Semântica específica de voxel, renderer ou física.
- Um `GameRoot` onisciente no core.
