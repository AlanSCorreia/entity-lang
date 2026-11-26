# Migração a partir do voxel-craft

O `entity-lang` reutiliza a arquitectura que já funcionava no voxel-craft, mas sem
nomes, tags ou tipos específicos de voxel.

## Mapeamento

| Antigo | Novo | Observação |
|---|---|---|
| VML (`.vml`) | EDL (`.edl`) | XML-like genérico de entidades/componentes |
| VSS (`.vss`) | ESL (`.esl`) | mesmos seletores e cascata; domínios explícitos |
| VAI + VSL | EBL (`.ebl`) | um único `module` com estados/eventos/timers |
| `SKILL::woodcutting` | igual | catálogo opcional via `SymbolCatalog` |
| `state patrol (default)` | igual | um default por módulo com states |
| `on`, `every`, `after`, `when` | igual | mesma semântica estrutural |

## O que foi portado

- `SymbolInterner` e `SymbolId`.
- Parser XML-like com comentários, atributos entre aspas, self-closing e spans.
- Compilação de seletores e cascata `(base + add) * multiply`.
- A ideia de estado padrão, transições, memória, sensores e timers escopados.
- A validação de símbolos e namespaces.

## O que mudou de propósito

- **Sem tags de voxel**: `block`, `item`, `ore-vein`, `biome` etc. não existem no core.
  O jogo declara seus componentes livremente em EDL.
- **Sem VAI/VSL legados**: o contrato é apenas V2; não há leitor de compatibilidade.
- **Sem runtime**: o parser entrega AST; a execução fica com o jogo.
- **Domínios ESL explícitos**: `stats` e `visual` no mesmo formato, como planejado.
- **Sem dependência de Bevy no core**: o adapter é um crate separado.

## Exemplo de tradução

Antes (VML):

```xml
<block id="stone" material="stone" required-tool="pickaxe" />
```

Depois (EDL):

```xml
<entity id="stone" class="block stone">
  <component name="block" material="stone" required-tool="pickaxe" />
</entity>
```

O jogo interpreta `component name="block"` como quiser; a linguagem não impõe
semântica de voxel.
