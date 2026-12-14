# Synchronizacja ruchu ust

`mouth()` dopasowuje usta postaci do mowy, wykorzystując kształty z narzędzia [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Używanie kształtów ust w wyrażeniach

`mouth()` używa miksu głównego w bieżącym czasie. `mouth([1])` używa ścieżki dźwiękowej 1. `mouth([0, 2])` używa wskazanych ścieżek.

Wynikiem jest jeden z poniższych kształtów:

| Kształt | Przykład | Zastosowanie |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Kształt ust Rhubarb A, z zamkniętymi wargami" width="140"> | Zamknięte usta dla głosek M, B oraz P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Kształt ust Rhubarb B, z zaciśniętymi zębami" width="140"> | Lekko otwarte usta z zaciśniętymi zębami, używane dla większości spółgłosek oraz głosek takich jak angielskie „ee”. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Kształt ust Rhubarb C, umiarkowanie otwarte" width="140"> | Otwarte usta dla samogłosek takich jak angielskie „eh” i „ae”. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Kształt ust Rhubarb D, szeroko otwarte" width="140"> | Szeroko otwarte usta dla samogłosek takich jak angielskie „aa”. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Kształt ust Rhubarb E, lekko zaokrąglone" width="140"> | Lekko zaokrąglone usta dla głosek takich jak w angielskich słowach „off” i „bird”. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Kształt ust Rhubarb F, ze ściągniętymi wargami" width="140"> | Ściągnięte wargi dla głosek takich jak w angielskich słowach „you”, „show” i „way”. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Kształt ust Rhubarb G, z górnymi zębami dotykającymi dolnej wargi" width="140"> | Górne zęby dotykające dolnej wargi dla głosek F oraz V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Kształt ust Rhubarb H, z językiem za górnymi zębami" width="140"> | Uniesiony język za górnymi zębami dla długich głosek L. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Kształt ust Rhubarb X, z rozluźnionymi zamkniętymi wargami" width="140"> | Rozluźniona pozycja spoczynkowa używana podczas przerw w mowie. |

Kształty od `A` do `F` są podstawowe. `G`, `H` oraz `X` to kształty rozszerzone, które mogą poprawić płynność animacji, jeśli grafika postaci je obsługuje.

Użyj `match`, aby przypisać kształt ust do wartości właściwości. Gałąź `_` obejmuje pozostałe kształty.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Gdy podgląd jest wciąż w trakcie analizy, `mouth()` informuje o trwającym ładowaniu. Eksport czeka na zakończenie analizy.

Ilustracje kształtów ust autorstwa Daniela Wolfa.
