# Publicação

Checklist para publicar `entity-lang` e `entity-lang-bevy` no crates.io.

## Pré-requisitos

- Árvore limpa e commitada.
- `cargo login` feito com um token com permissão de publish.
- `SCHEMA_VERSION` e versão do workspace alinhados.
- `CHANGELOG.md` atualizado.

## Validação

```bash
./tools/ci.sh
cargo package -p entity-lang
cargo publish --dry-run -p entity-lang
```

Se estiver inspecionando antes de commitar, use `--allow-dirty` apenas
localmente; a publicação real exige árvore limpa.

O adapter depende de `entity-lang = "0.2.0"` do registry. Ele só pode ser
empacotado/verificado depois que o core estiver publicado e o índice do
crates.io tiver atualizado; `--no-verify` não é suficiente para contornar essa
resolução.

Inspecione os arquivos incluídos do core:

```bash
cargo package -p entity-lang --list
```

Depois da publicação do core, repita para o adapter:

```bash
cargo package -p entity-lang-bevy
cargo publish --dry-run -p entity-lang-bevy
```

## Publicação

```bash
# 1. core primeiro
cargo publish -p entity-lang

# 2. aguarde o índice atualizar, então o adapter
cargo publish -p entity-lang-bevy

# 3. tag da release
git tag v0.2.0
git push origin v0.2.0
```

## Pós-publicação

- Confirme as páginas do crates.io e docs.rs.
- Verifique que `entity-lang-bevy` resolve `entity-lang = "0.2.0"` do registry.
- Atualize o README/roadmap se a versão mudar.
- Para a próxima release, siga a política de `docs/versioning.md`: major para
  breaking, minor para aditivo, patch para correções.

## Segurança

Não publique com credenciais em arquivos versionados. Use `cargo login` ou
variável de ambiente gerenciada pelo cofre do CI; nunca commite tokens.
