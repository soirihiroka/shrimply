# Desenvolvimento do editor

Compilar o Shrimply a partir do código-fonte requer pelo menos **70 GB** de
espaço livre em disco (**200 GB+ recomendados**). Execute todas as tarefas de
compilação e verificação em Rust por meio do `Makefile` da raiz.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila e inicia o Shrimply, registrando os logs em
`target/shrimply-dev.log`.

## Nix

Requer Nix 2.27+ no Linux x86-64 e usa o
[cache binário CUDA do NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Execute `nix develop --accept-flake-config` para abrir um shell de
desenvolvimento interativo.

## Compilação para Web

Requer o alvo `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` e a versão
da CLI `wasm-bindgen` fixada em `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` compila o site estático em `target/nori-web/site` (sirva por
HTTPS ou `localhost`; consulte [Web](web.md) para armazenamento e uso no
navegador), e `make nori-web-check` verifica o alvo do navegador.

## Substituições de ferramentas, verificações e Docker

- **Slang:** Baixado automaticamente durante a compilação; defina
  `SLANG_LIBRARY_DIR` e `SLANG_INCLUDE_DIR` para usar uma instalação local.
- **Ferramentas SPIR-V:** Defina `SPIRV_OPT` e `SPIRV_VAL` quando estiverem fora
  do `PATH`.
- **FFmpeg:** `make linux-ffmpeg` compila a versão fixada em `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` ignora as verificações de Python e documentação no macOS.

## Automação de janelas e substituições de tema

Inicie uma compilação de depuração com `SHRIMPLY_NORI_INSPECT=1` (passe um
caminho de projeto para abrir uma janela do editor) e envie comandos JSON
delimitados por quebra de linha na entrada padrão (`wait_for`, `snapshot`,
`click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); as
respostas chegam na saída padrão correspondidas por `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Aguarde a resposta `wait_for` antes de emitir comandos que dependem de o editor estar pronto. Omita `crop` para capturar o quadro inteiro. Para capturar parte dele, use um ID de nó de `snapshot` (como `preview`, `inspector` ou `timeline`) ou seus limites `[x, y, width, height]` em coordenadas lógicas de janela. O Ika captura os pixels compostos, incluindo qualquer interface sobreposta. O Nori leva em conta a margem da janela e a escala da tela, arredonda para fora para pixels inteiros e recorta ao quadro. A resposta inclui `origin`, `width` e `height` em pixels físicos. Um recorte vazio ou totalmente fora da tela retorna um erro sem gravar um arquivo.

| Variável de ambiente | Exemplo | Efeito |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Substitui o estilo da janela (`liquid-glass` no macOS, `material-expressive` no Android, `adwaita` nos demais sistemas). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Substitui a cor de destaque do tema (e a semente do Material Expressive). |

## Licenciamento

O Shrimply é licenciado sob a GNU General Public License, versão 3 ou posterior.
Consulte [Licenças](../licenses.md) para os termos de SDKs de GPU não livres,
RAW de câmera, FDK AAC e pesos de modelos.
