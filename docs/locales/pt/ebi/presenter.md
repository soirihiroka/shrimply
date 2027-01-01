# Presenter

A prévia web do Ebi abre automaticamente as animações de duração finita com pausas `page()` como apresentações. Use as setas para mudar de página e o ícone de quatro cantos para entrar ou sair da tela cheia.

* A reprodução começa ao abrir e pausa na primeira parada `page()`.
* <kbd>Direita</kbd>, <kbd>Page Down</kbd> ou <kbd>Espaço</kbd> avança para a próxima parada.
* <kbd>Esquerda</kbd> ou <kbd>Page Up</kbd> volta para a parada anterior (ou retorna à última parada alcançada durante uma transição).
* <kbd>F11</kbd> alterna a tela cheia; <kbd>Esc</kbd> sai da tela cheia.

Coloque `page()` na sequência de animação externa onde quer que a reprodução deva pausar. O apresentador também para ao final de qualquer animação após o último `page()`. A renderização comum do Ebi trata `page()` como duração zero. Use `wait(duration)` para pausas temporizadas. As camadas persistem entre as páginas, portanto oculte ou anime a saída dos elementos anteriores ao avançar.

```ebi-scene
scenes/presenter.ebi
```

Na CLI, renderize uma única parada com `ebi render deck.ebi --page 1 --output slide.png`, ou exporte todas as páginas em uma única passagem com `ebi pages deck.ebi --output slides/`.
