# Contrato de desenvolvimento — entity-lang

Este arquivo é a fonte de verdade do fluxo de trabalho do projeto. O OpenCode o
carrega automaticamente em todas as sessões.

## Mapa do projeto

- `crates/entity-lang`: núcleo sem Bevy/ECS. Parsers, AST, spans, validação e
  cascata de EDL, ESL e EBL.
- `crates/entity-lang-bevy`: adapter Bevy 0.20 (AssetLoaders, plugin, registry).
- `docs/`: especificação das linguagens, integração Bevy, migração e roadmap.
- `tools/ci.sh`: gate local (`fmt`, `clippy`, testes do workspace e `check` do
  exemplo Bevy).
- `.opencode/skills/`: skills de terceiros já instaladas (`rust-skills` e
  `bevy-*`).
- `.opencode/agents/rust-reviewer.md`: revisor Rust designado para o projeto.
- `.opencode/ATTRIBUTION.md`: origem, commit e licença de cada skill/agente.

## Gatilho: “Siga com a próxima etapa”

Quando o usuário escrever essa frase, ou um equivalente claro, execute o fluxo
abaixo.

### 1. Selecionar o item

1. Leia `docs/roadmap.md`.
2. Pegue o primeiro item não marcado (`- [ ]`) da fase atual.
3. Se houver mais de um item igualmente prioritário ou o item for ambíguo,
   pergunte antes de editar.
4. Anuncie: item escolhido, fase, arquivos prováveis e skills que serão
   carregadas.

### 2. Carregar as skills designadas

- Antes de editar qualquer `.rs` ou `Cargo.toml`: carregue `rust-skills`.
- Antes de editar `crates/entity-lang-bevy/**`: carregue também a(s) skill(s)
  Bevy relevante(s):
  - `bevy-core-concepts` para `App`, `Plugin`, schedules e `World`;
  - `bevy-assets` para `AssetServer`, `Handle<T>`, `LoadState` e `Assets<T>`;
  - `bevy-custom-assets` para `AssetLoader`, `LoadContext`, `Reader` e
    dependências;
  - `bevy-testing` para testes headless/determinísticos.
- Para EDL/ESL/EBL: leia `docs/language-spec.md` e use `rust-skills`.
- Não carregue skills irrelevantes só para “cumprir tabela”.

### 3. Implementar

- Em **Plan mode**, produza o plano e pare; não edite arquivos.
- Em **Build mode**, implemente em mudanças pequenas, com teste para cada
  comportamento novo ou corrigido.
- Respeite as regras permanentes abaixo.
- Não crie agentes, skills ou comandos novos sem pedido explícito.

### 4. Validar

1. Rode `./tools/ci.sh`.
2. Se falhar, corrija e rode de novo.
3. Não declare concluído com CI vermelho.

### 5. Revisar com o subagente designado

1. Invoque o subagente `rust-reviewer` com o diff/escopo da mudança.
2. O reviewer é somente-leitura; ele pode rodar CI e `git diff`.
3. Corrija todos os achados `[P0]` e `[P1]`.
4. Achados `[P2]` podem ficar, mas devem ser registrados no relatório final com
   justificativa.
5. Rode `./tools/ci.sh` novamente depois das correções.

### 6. Atualizar a documentação

- Marque o item em `docs/roadmap.md`.
- Atualize `docs/language-spec.md`, `docs/bevy-integration.md` e/ou `README.md`
  quando o comportamento público mudar.
- Mantenha o exemplo `crates/entity-lang-bevy/examples/load_assets.rs`
  funcionando.

### 7. Relatar

No fim, informe:

- item do roadmap concluído;
- arquivos alterados;
- skills carregadas;
- comandos de validação executados;
- resultado do `rust-reviewer` (P0/P1/P2);
- próximo item sugerido.

### Automação opcional

`./tools/next-step.sh [max_iteracoes] [session_id] [--commit] [--model ID]`
repete o gatilho acima até não haver `- [ ]` em `docs/roadmap.md`. Ele para
com árvore suja, item que não avançou, CI vermelho antes do commit ou limite
de iterações. Sem `session_id`, cria uma sessão dedicada em vez de usar
`--continue`. Com `--commit`, roda `./tools/ci.sh` e commita cada item
concluído. `--model`/`NEXT_STEP_MODEL` evita depender do modelo padrão do
agente. Usa `--auto`, então só rode quando quiser execução sem confirmação a
cada etapa.

## Regras permanentes

- **Core independente**: `crates/entity-lang` não depende de Bevy, ECS ou engine.
- **Sem dependência nova** sem justificativa explícita e aprovação.
- **Determinismo**: onde a ordem é observável, não itere `HashMap`/`HashSet`;
  use `BTreeMap`/`Vec`.
- **Sem legado**: não implemente compatibilidade com VML/VSS/VAI/VSL.
- **Erros**: parsers/validadores retornam `Diagnostic` com `ErrorKind` e span;
  sem `unwrap()`/`panic!` em entrada de usuário.
- **API pública**: evite quebra desnecessária; mantenha o README e a
  especificação sincronizados.
- **Skills/agentes**: use os instalados; para atualizar, registre origem, commit
  e licença em `.opencode/ATTRIBUTION.md`.
- **Commits**: só faça commit com pedido explícito do usuário.
- **Escopo**: não antecipe fases do roadmap sem pedido.

## Definição de pronto

Uma etapa só está concluída quando:

- [ ] `./tools/ci.sh` passa;
- [ ] há teste cobrindo o comportamento novo/corrigido;
- [ ] o `rust-reviewer` não reporta P0/P1;
- [ ] `docs/roadmap.md` e docs afetados estão atualizados;
- [ ] o relatório final foi entregue.
