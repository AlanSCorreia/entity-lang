# Versionamento e depreciação

O contrato das linguagens é versionado por `entity_lang::SCHEMA_VERSION`
(atualmente `1`, a versão assumida quando o cabeçalho é omitido). A faixa
aceita pelo build é exposta por `MIN_SCHEMA_VERSION`, `MAX_SCHEMA_VERSION` e
`SUPPORTED_SCHEMA_VERSIONS` (hoje `1..=2`);
`is_supported_schema_version(v)` responde se uma versão é aceita. A versão `2`
é opt-in: sintaxe nova, como o bloco `<schema>` do EDL, exige cabeçalho `2`.

## Cabeçalhos

| Linguagem | Cabeçalho | Obrigatório |
|---|---|---|
| EDL | `<edl version="1" ...>` | sim |
| ESL | `@version 1;` | não (default `SCHEMA_VERSION`) |
| EBL | `version 1;` dentro do `module` | não (default `SCHEMA_VERSION`) |

Arquivos sem cabeçalho em ESL/EBL são tratados como `SCHEMA_VERSION` para
compatibilidade com conteúdo anterior ao versionamento explícito. Versões
fora de `SUPPORTED_SCHEMA_VERSIONS` são rejeitadas pelo parser com
`Diagnostic` e span; a mensagem informa a faixa aceita. O EDL v1 continua
válido; o bloco `<schema>` é exclusivo do `version="2"`. ESL/EBL ainda usam a
gramática v1 quando declaram `@version 2`/`version 2`; a sintaxe própria da v2
chega na fase 1.3.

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
