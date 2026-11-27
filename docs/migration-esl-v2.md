# Migração para ESL/schema v2

A versão `2` é o contrato estável e o default de ESL/EBL a partir desta release.
Arquivos sem cabeçalho passam a ser tratados como v2; `version="1"`
(`@version 1;`/`version 1;`) continua aceito para conteúdo legado.

## Checklist rápido

1. Rode o formatter/parsers: `./tools/ci.sh` ou `entity-lang-fmt --check`.
2. Se um arquivo headerless precisa manter o comportamento antigo, adicione
   `@version 1;` (ESL) ou `version 1;` (EBL).
3. Resolva empates de cascata (`AmbiguousCascade`) com `@layer` ou opte por
   last-wins com `@cascade default;`.
4. Revise `calc(...)`, `clamp(...)` e `var(...)`: em v2 eles são expressões, não
   símbolos.
5. Se usa custom properties, confirme que a cascata global entre domínios é o
   comportamento desejado.
6. No Bevy, migre leitura manual para `EslBinding`/`EslResolved` e
   `ComponentBinding`.

## Mudanças observáveis

### Default de versão

```css
/* headerless: v2, strict, expressões ativas */
@domain stats;
entity.actor { health: calc(50 + 50); }

/* legado explícito: v1, last-wins, calc vira símbolo */
@version 1;
@domain stats;
entity.actor { health: calc(50+50); }
```

### Cascata strict por padrão

Em v2, duas declarações que casam a mesma propriedade com a mesma
`(layer, especificidade)` são ambíguas. APIs `try_*` retornam
`EslEvalError::AmbiguousCascade`; as APIs infalíveis usam o fallback
documentado.

Opções:

```css
/* 1. desambiguar com layer */
@layer base;
@domain stats;
entity { health: 100; }
@layer theme;
entity.actor { health: 120; }

/* 2. restaurar o comportamento antigo no arquivo inteiro */
@version 2;
@cascade default;
@domain stats;
entity { health: 100; }
entity.actor { health: 120; }
```

Layers posteriores vencem layers anteriores; regras sem layer têm prioridade
máxima. Modificadores `+`/`*` continuam acumulando.

### Custom properties são globais

Declarações `--nome` cascateiam entre `stats` e `visual`, por layer e
especificidade. Um `--token` declarado em `visual` pode ser usado em `stats`.
Ciclos, profundidade e `var()` ausente são erros de avaliação.

### Expressões

`calc()`, `clamp()` e `var()` mudam de `EslValue::Symbol` para
`EslValue::Expression` em v2. Consumidores que faziam `as_str()` ou
`resolve_symbol` sobre essas formas precisam tratar a nova variante ou manter
`@version 1;`.

### Schema EDL v2

O bloco `<schema>` exige `version="2"` e agora é estável: tipos `bool`, `int`
(ou `integer`), `float`, `color`, `enum` (`values="a,b,c"`) e `string`;
`min`/`max` para numéricos, `unit`, `scope="entity"`, `required` e `default`.
A validação ESL avalia expressões constantes e, com
`validate_esl_against_context`, resolve custom properties antes de checar tipo,
faixa, cor, enum e referência.

### Adapter Bevy

- `EslBinding` + `EslResolved`: resolução automática por entidade; ancestrais
  vêm de `ChildOf` e entidades sem binding viram gaps.
- `ComponentBindingRegistry`: aplica campos resolvidos em componentes ECS no
  `EslApplySet`, depois de `EslResolveSet`.
- Sistemas que leem `EslResolved`/componentes aplicados devem rodar após os sets
  correspondentes.

## Estratégia de compatibilidade

- `SCHEMA_VERSION = 2`; faixa aceita `1..=2`.
- v1 não recebe sintaxe nova; permanece válido e usa last-wins.
- v2 pode optar por last-wins com `@cascade default;`.
- Em v1 a diretiva `@cascade default;` é aceita como no-op; `@cascade strict`
  exige v2.
- `EslCascadePolicy::Default` foi renomeado para
  `EslCascadePolicy::LastWins`.
- Conteúdo antigo sem cabeçalho deve ser versionado explicitamente como `1` se
  depender da gramática anterior.

Golden files e testes de compatibilidade ficam em
`crates/entity-lang/tests/golden/` e `tests/golden.rs`.
