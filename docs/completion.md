# Autocomplete de `NAMESPACE::valor`

O core inclui um engine de autocomplete para símbolos EBL/ESL no formato
`NAMESPACE::valor`, além da CLI `entity-lang-complete`.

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

## CLI

```bash
cargo run -p entity-lang --bin entity-lang-complete -- \
  arquivo.ebl 42 \
  --value SKILL::woodcutting \
  --value SKILL::smithing
```

Imprime um valor por linha. Exit `0` em sucesso; `2` para argumentos, leitura ou
offset inválidos.

## Limitações desta versão

- Não há transporte LSP completo; o engine/CLI é a base para um servidor LSP
  futuro.
- O contexto é léxico: não verifica se o cursor está dentro de string/comentário.
- Só completa o valor depois de `NAMESPACE::`; não completa namespaces nem
  sugestões fora de símbolos.
- O catálogo precisa ser fornecido pelo host/CLI; não há leitura automática de
  `Cargo.toml` ou assets.
