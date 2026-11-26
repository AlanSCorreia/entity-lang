# Skills e agentes de terceiros

Este diretório contém apenas material já publicado por terceiros, copiado para uso
local neste projeto. Não são skills/agentes originais do `entity-lang`.

## rust-skills

- Fonte: <https://github.com/leonardomso/rust-skills>
- Commit: `0e94a9e517cb2539bfd30694f5d785f610c27374`
- Licença: MIT — Copyright (c) 2025 Leonardo Maldonado
- Licença preservada em: `rust-skills/LICENSE`
- Instalado em: `rust-skills/`

## bevy-skills (subconjunto)

- Fonte: <https://github.com/chrisgliddon/bevy-skills>
- Commit: `475ed421de043b0a8c1d248243f1e937962dfd02`
- Licença: MIT — Copyright (c) 2026 Chris Gliddon
- Licença preservada em: `LICENSE-bevy-skills`
- Skills instaladas:
  - `bevy-core-concepts/`
  - `bevy-assets/`
  - `bevy-custom-assets/`
  - `bevy-testing/`
  - `bevy-ecs-components/`
  - `bevy-ecs-queries/`
  - `bevy-ecs-systems/`

## rust-reviewer (agente)

- Fonte: <https://github.com/affaan-m/ECC/blob/main/agents/rust-reviewer.md>
- Commit: `4adeee6732a12d1540f49a4d50a38ce8c97f9a53`
- Licença: MIT — Copyright (c) 2026 Affaan Mustafa
- Instalado em: `.opencode/agents/rust-reviewer.md`
- Adaptações locais: frontmatter convertido para OpenCode V2 (`mode`, `permissions`),
  remoção de `tools`/`model` legados, contexto do `entity-lang` no início e troca de
  `skill: rust-patterns` por `skill: rust-skills`.
