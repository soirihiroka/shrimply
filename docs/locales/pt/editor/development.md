# Desenvolvimento do editor

Compilar o Shrimply a partir do código-fonte requer pelo menos **70 GB** de espaço livre em disco (**200 GB+ recomendados**). Todos os comandos Rust são executados pelo `Makefile` da raiz.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila e inicia o Shrimply e registra os logs em `target/shrimply-dev.log`.

## Nix

Requer Nix 2.27+ (Linux x86_64) e usa o [cache binário CUDA do NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Execute `nix develop --accept-flake-config` para abrir um shell de desenvolvimento.

## Compilação para Web

Requer o alvo `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` e uma CLI `wasm-bindgen` compatível com `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` compila o site estático em `target/nori-web/site` (sirva por HTTPS ou loopback no Chromium com WebGPU e File System Access habilitados). `make nori-web-check` verifica o alvo do navegador.

## Substituições de ferramentas

- **Slang**: baixado durante a compilação; defina `SLANG_LIBRARY_DIR` e `SLANG_INCLUDE_DIR` para usar uma cópia local.
- **Ferramentas SPIR-V**: defina `SPIRV_OPT` e `SPIRV_VAL` se estiverem fora do `PATH`.
- **FFmpeg**: `make linux-ffmpeg` compila a versão fixada do FFmpeg a partir de `external/ffmpeg`.

## Verificações e Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` ignora as verificações de Python e documentação no macOS.

## Automação de janelas e substituições de tema

Execute uma compilação de depuração com `SHRIMPLY_NORI_INSPECT=1` (passe um caminho de projeto para abrir uma janela do editor) e envie solicitações JSON delimitadas por quebra de linha na entrada padrão (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); as respostas chegam na saída padrão correspondidas por `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Variáveis de ambiente opcionais substituem a aparência salva ao iniciar:

| Variável | Exemplo | Efeito |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Substitui o estilo da janela (`liquid-glass` no macOS, `material-expressive` no Android, `adwaita` nos demais sistemas). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Substitui a cor de destaque do tema (e a semente do Material Expressive). |

## Licenciamento

O Shrimply é licenciado sob a GNU General Public License, versão 3 ou posterior. Para termos de SDK de GPU não livre, RAW de câmera e FDK AAC, consulte [Licenças](../licenses.md#nonfree-sdk-and-codec-terms); para configuração do worker de RAW de câmera, consulte [Codecs não livres](integrations/nonfree-codecs.md).
