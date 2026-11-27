# Versionamento e depreciação

O contrato das linguagens é versionado por `entity_lang::SCHEMA_VERSION`
(agora `2`, a versão assumida quando o cabeçalho é omitido). A faixa aceita pelo
build é exposta por `MIN_SCHEMA_VERSION`, `MAX_SCHEMA_VERSION` e
`SUPPORTED_SCHEMA_VERSIONS` (hoje `1..=2`);
`is_supported_schema_version(v)` responde se uma versão é aceita. A versão `2` é
o contrato estável atual; a versão `1` continua aceita para conteúdo legado.

## Cabeçalhos

| Linguagem | Cabeçalho | Obrigatório |
|---|---|---|
| EDL | `<edl version="2" ...>` | sim |
| ESL | `@version 2;` | não (default `SCHEMA_VERSION`) |
| EBL | `version 2;` dentro do `module` | não (default `SCHEMA_VERSION`) |

Arquivos sem cabeçalho em ESL/EBL assumem a versão atual (`2`). Para manter a
gramática antiga, declare `@version 1;`/`version 1;` explicitamente. Versões
fora de `SUPPORTED_SCHEMA_VERSIONS` são rejeitadas pelo parser com `Diagnostic` e
span; a mensagem informa a faixa aceita.

- EDL v1 continua válido; o bloco `<schema>` é exclusivo de `version="2"`.
- ESL v2 é o default: expressões, `@layer`, custom properties e
  `@cascade strict` estão ativos. `@cascade default;` restaura last-wins (em v1
  a diretiva é no-op; `@cascade strict` exige v2).
- EBL v2 usa a mesma gramática do módulo e mantém o runtime determinístico.
- O guia de migração está em
  [`migration-esl-v2.md`](migration-esl-v2.md).

## Política de compatibilidade

- **Mesma major**: mudanças aditivas são permitidas (novos itens, propriedades
  opcionais e capacidades que não alteram o significado de conteúdo existente).
- **Major nova**: necessária para remover sintaxe, mudar semântica de forma
  incompatível ou reinterpretar conteúdo existente.
- **Patch**: correções de bug, mensagens e documentação não mudam o contrato.
- O parser nunca deve aceitar uma major desconhecida silenciosamente.
- Passes de validação que acumulam vários problemas usam
  `entity_lang::Diagnostics`, que preserva a ordem de inserção, implementa
  `Display` para relatório e converte o conjunto em `Result` via
  `into_result()`.

## Depreciação

1. Marcar a sintaxe/campo como `deprecated` na especificação e no changelog da
   release.
2. Manter a funcionalidade funcionando por pelo menos uma minor.
3. Emitir aviso de depreciação quando houver canal de diagnóstico adequado
   (LSP/tooling); parsers atuais não têm warnings, então a documentação é a
   fonte.
4. Remover somente na próxima major, com migração documentada.

## Escopo

- A compatibilidade com VML/VSS/VAI/VSL antigos está fora do escopo; o contrato
  começa na versão 1 destas linguagens.
- Golden files e testes de compatibilidade por versão estão em
  `crates/entity-lang/tests/golden/` e `tests/golden.rs`.
