# Status do projeto

**Congelado em 2026-11-27.** Experimento pessoal encerrado.

- Não há desenvolvimento, suporte nem novas versões.
- O código permanece como referência de estudo.
- As versões `0.1.0` de `entity-lang` e `entity-lang-bevy` devem ser *yanked* no
  crates.io.

## Por que yank e não exclusão

O crates.io **não permite excluir** uma crate ou uma versão: nomes são
permanentes e o máximo que a API oferece é *yank*. Uma versão yanked:

- some da resolução de novas dependências (`cargo add`/`cargo update`);
- continua acessível para quem já tem lockfile;
- mantém a página da crate e a documentação no docs.rs.

## Como fazer o yank

1. Crie um token em <https://crates.io/settings/tokens> com escopo mínimo
   (`yank` para as duas crates, ou `publish-update`).
2. Autentique sem colar o token no histórico de shell, se possível:

   ```bash
   cargo login
   # cole o token quando solicitado
   ```

3. Na raiz do repositório:

   ```bash
   cargo yank entity-lang --version 0.1.0
   cargo yank entity-lang-bevy --version 0.1.0
   ```

4. Verifique pela API:

   ```bash
   curl -s https://crates.io/api/v1/crates/entity-lang \
     | jq -r '.versions[] | "\(.num) yanked=\(.yanked)"'
   ```

   Repita para `entity-lang-bevy`. Para reverter um yank:
   `cargo yank --undo entity-lang --version 0.1.0`.

## Congelamento do repositório

O repositório pode ser arquivado no GitHub (`gh repo archive`) para ficar
somente-leitura. Reverter: `gh repo unarchive`.
