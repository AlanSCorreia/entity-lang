# Roadmap

## 0.1 — Fundação (atual)

- [x] Workspace `entity-lang` + `entity-lang-bevy`.
- [x] EDL: entidades, componentes, namespaces e validação.
- [x] ESL: domínios `stats`/`visual`, seletores e cascata.
- [x] EBL: lexer, parser, AST e validação estrutural.
- [x] `SymbolCatalog` opcional.
- [x] AssetLoaders e plugin Bevy 0.20.
- [x] Exemplo Bevy carregando os três formatos.
- [x] CI local (`./tools/ci.sh`).

## 0.2 — Runtime ECS

- [ ] Interpretador de EBL com scheduler determinístico.
- [ ] Disparo de eventos com prioridade/fase e resultado tipado.
- [ ] Timers `every`/`after` com cancelamento por escopo de estado.
- [ ] Máquina de estados com `on enter`/`on exit`.
- [ ] Memória por entidade e persistência opcional.
- [ ] Transações atômicas com rollback.
- [ ] Orçamento de instruções por tick.
- [ ] Testes de replay/determinismo.

## 0.3 — Integração Bevy de runtime

- [ ] Componente `BehaviorInstance` e sistemas de tick.
- [ ] Eventos Bevy ↔ EBL.
- [ ] Mapeamento de efeitos EBL para comandos/sistemas do jogo.
- [ ] Catálogo de ações registrável pelo jogo.
- [ ] Exemplo jogável mínimo (entidade que patrulha e reage).

## 0.4 — Ferramentas

- [ ] Formatter EDL/ESL/EBL.
- [ ] Diagnósticos com spans em todos os erros.
- [ ] LSP/autocomplete de `NAMESPACE::valor`.
- [ ] Trace por módulo/handler.
- [ ] Perfil de custo por handler.

## 1.0 — Estabilização

- [ ] Schema versionado e política de depreciação.
- [ ] Golden files e testes de compatibilidade.
- [ ] Documentação de modding e sandbox.
- [ ] Publicação dos crates.

## Fora de escopo

- Compatibilidade com VML/VSS/VAI/VSL antigos.
- Semântica específica de voxel, renderer ou física.
- Um `GameRoot` onisciente no core.
