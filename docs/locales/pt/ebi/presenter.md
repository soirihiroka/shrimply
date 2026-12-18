# Ebi Presenter

Na prévia web do Ebi, escolha **Present** para iniciar uma apresentação de duração finita. Use **Fullscreen** para entrar em tela cheia e **Done** para voltar à linha do tempo.

* A reprodução começa ao abrir e pausa na primeira parada `page()`.
* <kbd>Direita</kbd>, <kbd>Page Down</kbd> ou <kbd>Espaço</kbd> avança para a próxima parada.
* <kbd>Esquerda</kbd> ou <kbd>Page Up</kbd> volta para a parada anterior (ou retorna à última parada alcançada durante uma transição).
* <kbd>F11</kbd> alterna a tela cheia; <kbd>Esc</kbd> sai da tela cheia.

Coloque `page()` na sequência de animação externa onde quer que a reprodução deva pausar. O apresentador também para ao final de qualquer animação após o último `page()`. A renderização comum do Ebi trata `page()` como duração zero. Use `wait(duration)` para pausas temporizadas. As camadas persistem entre as páginas, portanto oculte ou anime a saída dos elementos anteriores ao avançar.

```ebi-demo-open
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
