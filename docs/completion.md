# Autocomplete de símbolos e schema

O core inclui um engine de autocomplete para símbolos EBL/ESL no formato
`NAMESPACE::valor` e para nomes de componentes/campos a partir de um
`SchemaCatalog`, além da CLI `entity-lang-complete`.

## Biblioteca

```rust
use entity_lang::{completions, symbol_context, SymbolCatalog};

let mut catalog = SymbolCatalog::new();
catalog.register_values("SKILL", ["woodcutting", "smithing"]);

let source = "actor.grant(SKILL::wo)";
let offset = source.len() - 1; // antes de ')'

let context = symbol_context(source, offset).unwrap();
assert_eq!(context.namespace, "SKILL");
assert_eq!(context.prefix, "wo");

let items = completions(source, offset, &catalog);
assert_eq!(items[0].label, "woodcutting");
```

- `offset` é um byte offset no source; ele é limitado ao tamanho e arredondado
  para uma fronteira UTF-8.
- `symbol_context` só retorna contexto quando o cursor está na parte do valor,
  depois de `::`.
- `Completion::replace_start`/`replace_end` delimitam a palavra inteira, para o
  editor substituir o fragmento atual.
- Apenas namespaces registrados com conjunto fechado de valores
  (`register_values`) produzem sugestões; namespaces abertos/desconhecidos não
  podem ser enumerados.
- A ordem é determinística (`BTreeSet`).

## Completions de schema

```rust
use entity_lang::{schema_completions, Language, SchemaCatalog};

let items = schema_completions(source, offset, &schema, Language::Esl);
```

- Em EDL, completa o atributo `name` de `<component ...>` com os componentes do
  schema.
- Em ESL, completa propriedades dentro do corpo de uma regra. Em `stats` só
  campos numéricos são sugeridos; `visual` oferece todos os tipos.
- Em ESL v2, `schema_completions` também cobre os contextos abaixo.
- `SchemaCompletion::replace_start`/`replace_end` delimitam o nome atual.
- `SchemaCompletion::component` informa qual componente declara o campo; é
  `None` para nomes de componente, custom properties e símbolos, e o primeiro
  componente em ordem alfabética quando vários compartilham o mesmo campo.
- Os resultados são ordenados e deduplicados; nomes de campo compartilhados
  entre componentes aparecem uma vez.
- EBL não consome schema e retorna lista vazia.

## Completions ESL v2

`esl_completions(source, offset, Option<&SchemaCatalog>)` cobre a sintaxe v2 e
funciona sem schema quando o contexto não depende dele:

```rust
use entity_lang::esl_completions;

let source = "@version 2;\n@domain visual;\nentity { --accent: #fff; tint: var(--ac";
let items = esl_completions(source, source.len(), None);
assert_eq!(items[0].label, "--accent");
```

- Dentro de `var(--...)`, sugere custom properties declaradas no próprio source
  (`--nome:`), em ordem determinística; nomes dentro de strings/comentários são
  ignorados. Prefixos `var(`, `var(-` e `var(--` funcionam.
- Depois de `@cascade `, sugere `strict` e `default` (last-wins), apenas antes
  de regras (posição aceita pelo parser).
- Depois de `propriedade:` com schema, sugere valores de campos `enum`, com ou
  sem aspas; o range de substituição preserva as aspas existentes. Enums não são
  oferecidos em `stats`, que só aceita números.
- A precedência de contexto é `@cascade` → `var()` → valor de enum →
  propriedade. Labels são ordenados e deduplicados (`BTreeSet`).
- Sem schema, `esl_completions` ainda completa `var()` e `@cascade`; com schema,
  as completions de propriedade continuam disponíveis.

## CLI

```bash
cargo run -p entity-lang --bin entity-lang-complete -- \
  arquivo.ebl 42 \
  --value SKILL::woodcutting \
  --value SKILL::smithing
```

```bash
cargo run -p entity-lang --bin entity-lang-complete -- \
  arquivo.esl 42 --schema assets/core.edl
```

Imprime um valor por linha. Exit `0` em sucesso; `2` para argumentos, leitura ou
offset inválidos. Com `--schema`, o EDL é lido e o catálogo vem do bloco
`<schema>` (ou da inferência v1); completions de símbolo têm precedência e as de
schema são usadas quando não há símbolo no cursor. Para `.esl`, a CLI usa
`esl_completions`: `var()` e `@cascade` funcionam mesmo sem `--schema`, e enums
precisam de `--schema`.

## Limitações desta versão

- Não há transporte LSP completo; o engine/CLI é a base para um servidor LSP
  futuro.
- O contexto de símbolos é léxico e não verifica se o cursor está dentro de
  string/comentário; completions de schema em ESL ignoram strings/comentários.
- Só completa o valor depois de `NAMESPACE::`; não completa namespaces nem
  sugestões fora de símbolos.
- Completions de schema também são lexicais: exigem o atributo `name` fechado em
  EDL e não validam o arquivo inteiro.
- O catálogo precisa ser fornecido pelo host/CLI; não há leitura automática de
  `Cargo.toml` ou assets.
