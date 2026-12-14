# Sincronización labial

`mouth()` sincroniza la boca de un personaje con el habla usando las formas de [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Uso de formas de boca en expresiones

`mouth()` utiliza la mezcla maestra en el tiempo actual. `mouth([1])` utiliza la pista de audio 1. `mouth([0, 2])` utiliza esas pistas.

El resultado es una de estas formas:

| Forma | Ejemplo | Uso |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Forma de boca A de Rhubarb, con los labios cerrados" width="140"> | Boca cerrada para sonidos M, B y P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Forma de boca B de Rhubarb, con los dientes apretados" width="140"> | Boca ligeramente abierta con los dientes apretados, usada para la mayoría de las consonantes y sonidos como «ee» en inglés. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Forma de boca C de Rhubarb, moderadamente abierta" width="140"> | Boca abierta para vocales como «eh» y «ae» en inglés. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Forma de boca D de Rhubarb, muy abierta" width="140"> | Boca muy abierta para vocales como «aa» en inglés. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Forma de boca E de Rhubarb, ligeramente redondeada" width="140"> | Boca ligeramente redondeada para sonidos como «off» y «bird» en inglés. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Forma de boca F de Rhubarb, con los labios fruncidos" width="140"> | Labios fruncidos para sonidos como «you», «show» y «way» en inglés. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Forma de boca G de Rhubarb, con los dientes superiores tocando el labio inferior" width="140"> | Dientes superiores tocando el labio inferior para sonidos F y V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Forma de boca H de Rhubarb, con la lengua detrás de los dientes superiores" width="140"> | Lengua elevada detrás de los dientes superiores para sonidos L largos. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Forma de boca X de Rhubarb, con los labios cerrados y relajados" width="140"> | Posición de reposo relajada usada para pausas en el habla. |

De la `A` a la `F` son las formas básicas. `G`, `H` y `X` son formas extendidas que pueden mejorar la animación cuando la ilustración del personaje las admite.

Usa `match` para asignar la forma de la boca al valor de una propiedad. El caso `_` cubre las formas restantes.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Mientras una vista previa aún se está analizando, `mouth()` informa que se está cargando. La exportación espera hasta que finalice el análisis.

Ilustraciones de las formas de boca por Daniel Wolf.
