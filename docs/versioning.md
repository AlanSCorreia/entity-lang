# Versionamento e depreciação

O contrato das linguagens é versionado por `entity_lang::SCHEMA_VERSION`
(atualmente `1`). A faixa aceita pelo build é exposta por
`MIN_SCHEMA_VERSION`, `MAX_SCHEMA_VERSION` e `SUPPORTED_SCHEMA_VERSIONS`;
`is_supported_schema_version(v)` responde se uma versão é aceita.

## Cabeçalhos

| Linguagem | Cabeçalho | Obrigatório |
|---|---|---|
| EDL | `<edl version="1" ...>` | sim |
| ESL | `@version 1;` | não (default atual) |
| EBL | `version 1;` dentro do `module` | não (default atual) |

Arquivos sem cabeçalho em ESL/EBL são tratados como `SCHEMA_VERSION` para
compatibilidade com conteúdo anterior ao versionamento explícito. Versões
fora de `SUPPORTED_SCHEMA_VERSIONS` são rejeitadas pelo parser com
`Diagnostic` e span; a mensagem informa a faixa aceita.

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
