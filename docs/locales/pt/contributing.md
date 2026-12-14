# Contribuindo

Leia os [termos de contribuição](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md) antes de enviar uma alteração.

## Documentação

A documentação usa a versão do Bun fixada em `docs/package.json`. Instale o Rust por meio do rustup e instale o Clang para o playground do Ebi. A compilação instala o alvo WebAssembly do Rust e baixa a CLI do wasm-bindgen fixada quando necessário no Linux e no macOS.

A partir da raiz do repositório, faça o checkout dos ícones usados pela documentação.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Em `docs/`, execute `bun install --frozen-lockfile` e `bun run dev` para a pré-visualização ao vivo. A partir da raiz do repositório, `make docs-check` valida links e âncoras e compila `docs/build/`.

Para o Cloudflare Pages, use a raiz do repositório, `make docs` como comando de compilação e `docs/build` como diretório de saída.
