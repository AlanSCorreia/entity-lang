# Formatter EDL/ESL/EBL

O crate `entity-lang` inclui um formatter de layout para EDL, ESL e EBL, além
do binário `entity-lang-fmt`.

## CLI

```bash
# formata no lugar
cargo run -p entity-lang --bin entity-lang-fmt -- assets/core.edl assets/theme.esl

# apenas verifica (exit 1 se algo precisa mudar)
cargo run -p entity-lang --bin entity-lang-fmt -- --check assets/core.edl assets/theme.esl
```

Códigos de saída:

- `0`: tudo formatado ou formatado com sucesso;
- `1`: `--check` encontrou arquivo fora do padrão;
- `2`: erro de leitura, extensão desconhecida ou diagnóstico de parse.

Extensões aceitas: `.edl`, `.esl`, `.ebl` (case-insensitive).

## Biblioteca

```rust
use entity_lang::{format_ebl, format_edl, format_esl, format_source, Language};

let formatted = format_edl(source)?;
let formatted = format_source(Language::Ebl, source)?;
```

`Language::from_path`/`from_extension` detectam a linguagem. Toda função formata
e valida o resultado com o parser correspondente; erros retornam
[`Diagnostic`](../crates/entity-lang/src/error.rs). No EDL, o formatter não
resolve `extends` nem `<include>` e não valida instâncias de componentes contra
o schema. A estrutura do documento (tags, ids duplicados) e o bloco `<schema>`
continuam validados por `parse_edl_unresolved`. Para instâncias e `extends`, use
`parse_edl` ou `validate_edl`; para incluir `<include>`, use
`parse_edl_with_includes`. No ESL v2, `@version`, `@layer`, `@cascade`, custom
properties e expressões `calc`/`clamp`/`var` são preservados como texto e
reparseados após o layout.

## O que o formatter normaliza

- CRLF/CR para LF;
- espaços no fim das linhas;
- indentação em múltiplos de 4 espaços:
  - EDL: aninhamento de tags e comentários;
  - ESL/EBL: chaves `{}` fora de strings/comentários;
- no máximo uma linha em branco consecutiva (fora de strings multilinha);
- newline final.

## O que ele preserva

- comentários (`<!-- -->`, `/* */`, `//` em EBL);
- conteúdo de strings, inclusive strings multilinha;
- ordem de tags, declarações, regras e statements;
- atributos, expressões e espaços internos.

## Limitações

- Não reflowa tags/atributos nem quebra statements em várias linhas.
- Não adiciona/remove espaços ao redor de `=`, `:` ou operadores.
- Strings multilinha têm as linhas internas preservadas verbatim, sem
  reindentação.
- O formatter é conservador: prefere não mexer no conteúdo a inventar uma
  formatação diferente da intenção original.
- O layout do bloco `<schema>` do EDL v2 é o mesmo de qualquer tag; o formatter
  valida o schema, mas não o reescreve nem aplica defaults.

Essas limitações são intencionais na primeira versão; um pretty-printer
completo baseado em AST pode vir depois.
