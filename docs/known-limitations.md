# Limitações conhecidas

Estado após a rodada de automação que concluiu as fases 1.1 a 2.0.

## Resolvidas

- **Formatter EDL exigia resolução semântica.** `format_edl` usava `parse_edl`,
  que resolve `extends` e rejeita prefabs de outro arquivo. Agora usa
  `parse_edl_unresolved`: não resolve `extends`/`<include>` nem valida
  instâncias contra o schema, mas a estrutura do documento e o bloco `<schema>`
  continuam validados. Por isso arquivos com `extends` externo são formatados
  isoladamente. Instâncias e `extends` ficam com `parse_edl`/`validate_edl`;
  includes exigem `parse_edl_with_includes`.
- **Span de `required` herdado apontava para o prefab.** O diagnóstico de campo
  obrigatório ausente agora aponta para a entidade concreta que estende o
  prefab, não para o componente original.
- **`SchemaCompletion` não dizia de onde vinha o campo.** O novo campo
  `component: Option<String>` identifica o componente que declara a propriedade;
  em empate, vence o primeiro componente em ordem alfabética.
- **Helpers de diretório temporário duplicados nos testes de CLI.** Unificados
  em `crates/entity-lang/tests/common/mod.rs`.
- **Completions EDL paravam no primeiro atributo malformado.** O scanner de
  `name=""` agora pula tokens sem `=` e valores sem aspas, então um atributo
  anterior inválido não desabilita a sugestão dos seguintes.

## Aceitas

- **Números ESL são `f32`.** Inteiros acima de 2^24 podem perder precisão.
  Corrigir exige trocar `EslValue` e o `Value` do runtime para `f64`, uma quebra
  de API pública que não se justifica numa versão 0.x sem necessidade concreta.
  Use valores dentro de ±16.777.216 em `stats` ou mantenha o valor exato no
  componente e referencie-o com `calc`.
- **O scanner de completions ESL é O(n) por chamada.** Para a CLI e para um
  arquivo típico o custo é irrelevante. Um servidor LSP com arquivos grandes vai
  querer um índice incremental; fica para a fase de transporte LSP.
- **Referências não cruzam namespace sem qualificação.** `scope="entity"`
  resolve o id no namespace da própria entidade; para outro namespace, use
  `ns::id`. É a regra determinística documentada em `language-spec.md`.
- **Publicação de 0.2.0 ainda não feita.** É uma etapa de release, não uma
  limitação de código; depende de token do crates.io e da checklist em
  `publishing.md`.

## Dívidas de API

- `EdlComponent`/`EdlEntity`/`EdlDocument`/`SchemaCompletion` têm campos
  públicos e não são `#[non_exhaustive]`. Adicionar campos quebra construção
  literal externa; a decisão de congelar o layout fica para antes de um `1.0`.
- `format_edl` não valida instâncias, `extends` nem includes por design. Quem
  precisa do pipeline completo deve chamar o formatter e depois
  `parse_edl`/`parse_edl_with_includes`.
