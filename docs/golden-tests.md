# Golden files e compatibilidade

Fixtures canônicas em `crates/entity-lang/tests/golden/`:

| Arquivo | Cobre |
|---|---|
| `core.edl` + `.golden` | header, entidades, componentes, hierarquia e namespaces |
| `schema_v2.edl` + `.golden` | EDL v2 com `<schema>`, tipos, limites, unidade e validação |
| `theme.esl` + `.golden` | `@version`, domínios, seletores, cascata stats/visual |
| `esl_v2.esl` + `.golden` | `@cascade strict`, `@layer`, custom properties, `calc`/`clamp`/`var` |
| `bandit.ebl` + `.golden` | `version`, memória, senses, estados, handlers, timers e transação |
| `legacy.esl` / `legacy.ebl` | ausência de cabeçalho → versão atual |
| `unsupported.*` | versão futura rejeitada com `Diagnostic` e span |

O teste `tests/golden.rs` verifica:

1. parse e validação das fixtures;
2. propriedades semânticas (entidades, cascata ESL, estados/handlers EBL);
3. `format_*` igual ao `.golden` correspondente;
4. idempotência do formatter;
5. default de versão em arquivos legados;
6. rejeição de versões não suportadas.

## Atualizar goldens

Depois de uma mudança intencional no formatter ou nas fixtures:

```bash
./tools/golden.sh
git diff crates/entity-lang/tests/golden
```

Revise o diff antes de commitar. O CI compara a saída do formatter com os
goldens; divergência quebra os testes.

## Política

- Mudanças em goldens são mudanças de contrato observável; trate-as como
  breaking/compatíveis conforme `docs/versioning.md`.
- Adicione uma fixture de versão não suportada ao introduzir uma nova major.
- Não remova fixtures antigas sem uma decisão de depreciação documentada.
