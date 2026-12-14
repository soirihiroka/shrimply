# Ebi Presenter

Abra uma apresentação de slides 2D finita diretamente com `ebi-presenter deck.ebi`.

* A reprodução começa ao abrir e pausa na primeira parada `page()`.
* <kbd>Direita</kbd>, <kbd>Page Down</kbd> ou <kbd>Espaço</kbd> avança para a próxima parada.
* <kbd>Esquerda</kbd> ou <kbd>Page Up</kbd> volta para a parada anterior (ou retorna à última parada alcançada durante uma transição).
* <kbd>F11</kbd> alterna a tela cheia; <kbd>Esc</kbd> sai da tela cheia.

Coloque `page()` na sequência de animação externa onde quer que a reprodução deva pausar. O apresentador também para ao final de qualquer animação após o último `page()`. A renderização comum do Ebi trata `page()` como duração zero. Use `wait(duration)` para pausas temporizadas. As camadas persistem entre as páginas, portanto oculte ou anime a saída dos elementos anteriores ao avançar.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Pacotes de lançamento

Tags que começam com `ebi-presenter-v` publicam pacotes de lançamento no GitHub Releases:

* **Linux (x86_64)** tem como alvo o Ubuntu 26.04 com Vulkan e Wayland ou X11.
* **macOS (Apple Silicon)**: inclui bibliotecas nativas em `lib/`; mantenha esse diretório ao lado do executável.
