# Sincronização labial

`mouth()` alinha a boca de um personagem à fala, usando as formas do [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Usando formas de boca em expressões

`mouth()` usa a mixagem principal no tempo atual. `mouth([1])` usa a faixa de áudio 1. `mouth([0, 2])` usa essas faixas.

O resultado é uma destas formas:

| Forma | Exemplo | Uso |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Forma de boca Rhubarb A, com lábios fechados" width="140"> | Boca fechada para os sons M, B e P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Forma de boca Rhubarb B, com dentes cerrados" width="140"> | Boca levemente aberta com os dentes cerrados, usada para a maioria das consoantes e sons como “i” longo. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Forma de boca Rhubarb C, moderadamente aberta" width="140"> | Boca aberta para vogais como “é” e “ae”. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Forma de boca Rhubarb D, bem aberta" width="140"> | Boca bem aberta para vogais como “á”. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Forma de boca Rhubarb E, levemente arredondada" width="140"> | Boca levemente arredondada para sons como “ó” e vogais médias arredondadas. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Forma de boca Rhubarb F, com lábios projetados" width="140"> | Lábios projetados para sons como “u”, “x” e “w”. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Forma de boca Rhubarb G, com os dentes superiores tocando o lábio inferior" width="140"> | Dentes superiores tocando o lábio inferior para sons de F e V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Forma de boca Rhubarb H, com a língua atrás dos dentes superiores" width="140"> | Língua elevada atrás dos dentes superiores para sons prolongados de L. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Forma de boca Rhubarb X, com lábios fechados e relaxados" width="140"> | Posição de repouso relaxada usada para pausas na fala. |

`A` até `F` são as formas básicas. `G`, `H` e `X` são formas estendidas que podem melhorar a animação quando a arte do personagem oferecer suporte a elas.

Use `match` para mapear a forma da boca para o valor de uma propriedade. O caso `_` cobre as formas restantes.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Enquanto a pré-visualização ainda estiver analisando, `mouth()` informa que está carregando. A exportação aguarda até que a análise termine.

Ilustrações das formas de boca por Daniel Wolf.
