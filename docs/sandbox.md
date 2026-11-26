# Sandbox e conteúdo não confiável

O `entity-lang` não executa código nativo de mods. EDL, ESL e EBL são dados
declarativos interpretados pelo runtime; o efeito real só acontece quando o host
aplica um `Command` ou executa uma `BehaviorBridge`/`BehaviorEffectHandler`.

## Modelo de ameaça

- **Conteúdo do mod**: não confiável (arquivos de terceiros).
- **Host do jogo**: confiável; é a fronteira de segurança.
- **Runtime**: determinístico, sem I/O, rede, filesystem ou acesso direto a
  componentes do jogo.
- O host pode expor sentidos, membros e ações; cada exposição amplia a
  superfície de ataque.

## O que o núcleo oferece

- Parsers e validadores retornam `Diagnostic` com span em vez de executar dados.
- `SymbolCatalog` permite allowlist de namespaces/valores.
- Orçamento de instruções por tick (`TickConfig::instruction_budget`).
- Transações com rollback de memória e comandos em `HostError`.
- Timers/eventos/transições determinísticos.
- Runtime sem `unsafe`, I/O ou rede.
- Formatter e autocomplete também não executam conteúdo.

## O que o host deve garantir

### Entrada e parsing

- Limitar tamanho de arquivos e quantidade de entidades/regras/handlers.
- Tratar `Diagnostic` como erro de mod, com linha/coluna.
- Rejeitar versões não suportadas (`SCHEMA_VERSION`).
- Resolver `require`/referências apenas em diretórios permitidos do mod; nunca
  permitir path traversal.

### Capacidades

- Allowlist explícita de sentidos, membros e ações; **default deny** para nomes
  desconhecidos.
- Não expor segredos, caminhos internos, dados de outros jogadores ou APIs de
  filesystem/rede.
- Validar argumentos de ações (tipos, faixas, entidades permitidas).
- Tratar retornos de sentidos como dados não confiáveis; não confie em
  `target`/`distance` sem validar.

### Efeitos

- Preferir `CommandBuffer` a mutações diretas na bridge; mutações diretas não
  são revertidas por `transaction`.
- Aplicar comandos só após tick bem-sucedido.
- Limitar quantidade/tamanho de comandos, eventos e memória por tick.
- Aplicar efeitos através de `BehaviorActionCatalog` (allowlist por nome) ou
  `BehaviorEffectHandler` com validação.

### Determinismo e repetição

- Não usar relógio de parede, RNG não semeado ou ordem de `HashMap` no host.
- Replays devem produzir a mesma sequência de comandos/estado.
- Orçamento e timers devem usar taxa fixa coerente com `Time<Fixed>`.

### Persistência

- Memória é do host: serialização/desserialização, limite de tamanho e validação
  são responsabilidade do jogo.
- Não confie em memória restaurada de um mod como estado íntegro.

## Bevy

O adapter expõe:

- `BehaviorBridge` para leituras/sentidos e conversão de chamadas em comandos;
- `BehaviorEffectPlugin`/`BehaviorEffectHandler` para aplicar efeitos;
- `BehaviorActionCatalog` para allowlist de ações por nome;
- `BehaviorEvent`/`BehaviorEmit` como messages;
- `BehaviorRuntime`/`BehaviorInstance` para tick fixo.

O `BehaviorEffectHandler` roda em sistema exclusivo e recebe `&mut World`; ele é
código do host e deve validar tudo que veio do mod.

## Checklist rápido

- [ ] Tamanho de arquivo/entidades/regras limitado.
- [ ] Versão verificada.
- [ ] `SymbolCatalog` fechado quando possível.
- [ ] Ações/sentidos/membros com allowlist e default deny.
- [ ] Argumentos e retornos validados.
- [ ] Comandos/eventos/memória limitados por tick.
- [ ] Transações usadas para efeitos revertíveis.
- [ ] RNG/relógio controlados pelo host.
- [ ] Nenhum segredo exposto.
- [ ] Caminhos de mod confinados.
- [ ] CI/testes de replay e golden verdes.

## Limitações

Isto é um modelo de capacidades no nível da linguagem, não um sandbox de SO. Se
o host executar plugins nativos de terceiros, ele precisa de isolamento do
sistema operacional (containers, seccomp, permissões etc.) além do
`entity-lang`.
