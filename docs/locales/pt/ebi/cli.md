# CLI

O [instalador da CLI de desktop](../editor/cli.md) adiciona tanto `ebi` quanto
`shrimply`. Execute as ferramentas do Ebi diretamente com `ebi` ou por meio de `shrimply ebi`.
O binário autônomo `ebi` também oferece suporte a essas ferramentas.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Scripts e sessões interativas

`ebi run FILE` imprime o valor da expressão final ou de um `return`
explícito. Uma entrada sem resultado imprime `()`. Use `ebi run -` para a entrada
padrão, ou `--json` para um resultado estruturado.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

No prompt do Ebi, digite expressões ou defina funções.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

No REPL, pressione Tab para autocompletar nomes, membros e argumentos nomeados do Ebi.
Use as teclas de seta para editar a linha ou recuperar o histórico da sessão. Blocos e
chamadas abertos continuam no prompt `...`. Ctrl-C limpa a entrada atual, `.reset`
limpa as definições da sessão e Ctrl-D ou `.exit` encerra a sessão.
Importações e ativos são resolvidos a partir do diretório atual para stdin e para o REPL,
e a partir do diretório do script para `ebi run FILE`. Ambos os subcomandos também funcionam
com `shrimply ebi`.

## Subcomandos

* `lint`: analisa sintaticamente e verifica os tipos do arquivo de entrada e de suas importações, relatando
  avisos estáticos de desempenho sem carregar ativos de dados nem construir quadros.
* `check`: avalia completamente os valores, valida contratos visuais e força
  verificações nativas de geometria.
* `fmt FILE`: imprime o código-fonte formatado de forma canônica sem avaliá-lo. Use
  `--check` para sair com código 1 se forem necessárias alterações, `--write` para atualizar no local
  de forma atômica, ou `-` para stdin. Flags de layout: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Combine `lint`/`check --check-format`
  com `--deny-warnings` para exigir a formatação (código `F101`).
* `duration`: calcula a duração exata da linha do tempo sem renderizar. Relata
  `forever` (com o prefixo finito) para animações indefinidas explícitas.
* `inspect`: exporta dependências de código-fonte, entradas refletidas, tipos e símbolos
  resolvidos, layout temporal, evidências de verificação e diagnósticos em JSON.
* `render` / `pages` / `video` / `watch`: renderize um único quadro (`--time`, `--frame` ou `--page` baseado em 1), renderize todas as páginas da apresentação para um diretório de saída (`pages --output DIR`), exporte vídeo H.264 MP4 ou monitore alterações no sistema de arquivos e renderize novamente automaticamente. A exportação de vídeo requer uma `--duration` finita para cenas indefinidas.
* `profile`: mede a preparação e as passagens de quadro frias e quentes sem
  rasterizar nem codificar PNGs.

A instalação de desktop envia quadros da GPU para o codificador H.264 da plataforma
tanto com `ebi video` quanto com `shrimply ebi video`. O executável autônomo compilado
separadamente aceita `--ffmpeg PATH` e transmite RGBA para o
executável FFmpeg selecionado.

## Sobrescritas de entradas refletidas

Passe valores JSON tipados para entradas `reflect(...)` com `--set`. Salve este exemplo como `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Padrões, flags e códigos de saída

* Padrões: `1920×1080`, `30` FPS e `96` DPI (sobrescreva com
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` emite progresso JSON local à fase em stderr sem alterar
  stdout.
* `--warn-operations N` e `--warn-prepare-ms N` ajustam os limiares de aviso
  (não os limites de execução).
* Código de saída: `0` para sucesso, `1` para erros de validação/avaliação ou
  avisos rejeitados por `--deny-warnings`, `2` para argumentos inválidos.
