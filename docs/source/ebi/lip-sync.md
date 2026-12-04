# Lip sync

`mouth()` matches a character's mouth to speech, using the shapes from
[Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Using mouth shapes in expressions

`mouth()` uses the master mix at the current time. `mouth([1])` uses audio
track 1. `mouth([0, 2])` uses those tracks.

The result is one of these shapes:

| Shape | Example | Use |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.png" alt="Rhubarb mouth shape A, with closed lips" width="140"> | Closed mouth for M, B, and P sounds. |
| `B` | <img src="../img/rhubarb/lisa-B.png" alt="Rhubarb mouth shape B, with clenched teeth" width="140"> | Slightly open mouth with clenched teeth, used for most consonants and sounds such as “ee.” |
| `C` | <img src="../img/rhubarb/lisa-C.png" alt="Rhubarb mouth shape C, moderately open" width="140"> | Open mouth for vowels such as “eh” and “ae.” |
| `D` | <img src="../img/rhubarb/lisa-D.png" alt="Rhubarb mouth shape D, wide open" width="140"> | Wide-open mouth for vowels such as “aa.” |
| `E` | <img src="../img/rhubarb/lisa-E.png" alt="Rhubarb mouth shape E, slightly rounded" width="140"> | Slightly rounded mouth for sounds such as “off” and “bird.” |
| `F` | <img src="../img/rhubarb/lisa-F.png" alt="Rhubarb mouth shape F, with puckered lips" width="140"> | Puckered lips for sounds such as “you,” “show,” and “way.” |
| `G` | <img src="../img/rhubarb/lisa-G.png" alt="Rhubarb mouth shape G, with upper teeth touching the lower lip" width="140"> | Upper teeth touching the lower lip for F and V sounds. |
| `H` | <img src="../img/rhubarb/lisa-H.png" alt="Rhubarb mouth shape H, with the tongue behind the upper teeth" width="140"> | Raised tongue behind the upper teeth for long L sounds. |
| `X` | <img src="../img/rhubarb/lisa-X.png" alt="Rhubarb mouth shape X, with relaxed closed lips" width="140"> | Relaxed idle position used for pauses in speech. |

`A` through `F` are the basic shapes. `G`, `H`, and `X` are extended
shapes that can improve animation when the character artwork supports them.

Use `match` to map the mouth shape to a property value. The `_` case
covers the remaining shapes.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

While a preview is still analyzing, `mouth()` reports that it is loading.
Export waits until analysis finishes.

The mouth-shape images are from the Rhubarb Lip Sync README and are used under
its MIT License.
