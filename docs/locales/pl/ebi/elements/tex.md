# Tex

`Tex` składa zapis matematyczny w elemencie Box. Wykorzystuje [RaTeX](https://github.com/erweixin/RaTeX)
i obsługuje [składnię KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

W przypadku wielowierszowego zapisu matematycznego użyj dosłownej treści znacznika. W napisach Ebi poprzedź napis
prefiksem `r`, aby zachować nawiasy klamrowe, i wpisuj dwa ukośniki wsteczne dla każdego ukośnika LaTeX,
jak w `Tex(r"\\sum_{i=1}^n i")`. Ebi domyślnie używa stylu blokowego.
Pojedyncze znaki dolara lub `\(…\)` wybierają styl śródtekstowy. Użyj `display=false`, aby
ustawić styl śródtekstowy jawnie. `font_size` określa rozmiar zapisu matematycznego, `color` ustawia kolor
znaków wzoru, a `fill` ustawia tło elementu Box. Opcje elementu Box, takie jak dopełnienie i wyrównanie,
dotyczą całego wzoru.

Ustaw `font` na `"math"` (domyślnie), `"serif"`, `"sans-serif"` lub `"monospace"`.
`font_weight` wybiera najbliższą wbudowaną grubość, gdzie `400` oznacza pismo zwykłe, a
`700` pogrubione. Ustawienia te dotyczą nieostylowanych glifów matematycznych. Nieobsługiwane symbole
używają standardowego kroju matematycznego, a wbudowany krój o stałej szerokości ma jedną grubość.
Użyj poleceń takich jak `\mathcal{F}` oraz `\mathbb{R}`, aby ostylować pojedyncze symbole.

Użyj `.select(part=...)`, aby wyróżnić fragment wzoru, oraz `.select()`, aby wyczyścić
wyróżnienie. Przekaż do `.edit(...)` nowy wzór, aby zastąpić go w całości, lub dodaj
`part=`, aby zastąpić jeden fragment. `occurrence=2` wskazuje drugi pasujący
fragment w kolejności występowania w źródle. Wybierz kompletny fragment, taki jak `x^2`, `\alpha`
lub `\frac{1}{2}`. Edycje utrzymują niezmienione fragmenty razem podczas ponownego
układania równania. Ograniczniki zmieniają rozmiar wraz ze wzorem, a nowe znaki płynnie się pojawiają po
wygaszeniu starych. Edycja czyści zaznaczenie.
