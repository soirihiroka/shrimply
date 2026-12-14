# DataFrame'ler ve SQL

Ebi, tür belirtilmiş kayıt listelerini `DataFrame` sütun işlemleriyle veya `query<T>` aracılığıyla gömülü SQL ile dönüştürmenize olanak tanır. Her ikisi de [Grafikler](../elements/charts.md) için hazır, tür belirtilmiş veriler üretir.

## DataFrame'ler

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

Kesme eşiğini ayarlamak için **Minimum Kare** değerini değiştirin. Satırlara veya bir sütuna tür belirtilmiş bir `List` olarak tekrar ihtiyaç duyduğunuzda `.to_list()` çağrısı yapın.

### Satır ve sütun işlemleri

| İşlem | Amaç |
| --- | --- |
| `df["value"]` | Tür belirtilmiş bir sütunu (`Series`) ayıklar. |
| `df.select(["x", "y"])` | Belirli sütunları tutar. |
| `df[df["value"] > 0]` | `df` üzerinden oluşturulan bir boole maskesiyle satırları filtreler. |
| `df.assign(ratio=df["x"] / df["y"])` | Bir sütun ekler veya değiştirir. |
| `df.sort_values("value", ascending=false)` | Satırları sıralar. |
| `df.head(5)`, `df.tail(5)` | İlk veya son satırları alır. |
| `df.groupby("category").agg({value="sum"})` | Grup başına satırları toplar. |
| `df.merge(other, on="id", how="left")` | Veri çerçevelerini bir anahtar sütun üzerinde birleştirir. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Bir sütunu özetler. |
| `df["value"].isna()`, `.fillna(0)` | Eksik değerleri algılar veya değiştirir. |
| `df.dropna(subset=["value"])` | Seçili sütunlarda eksik değer içeren satırları bırakır. |

Her işlem yeni bir değiştirilemez `DataFrame` döndürür. Sütun adları sabit değerler olmalı ve boole maskeleri filtrelenen veri çerçevesinden gelmelidir.

## SQL sorguları

Tür belirtilmiş bir veya daha fazla kayıt listesi üzerinde SQL çalıştırmak ve denetlenmiş bir `List<T>` almak için `query<T>` kullanın:

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

Sonuç satırlarını filtrelemek için **Minimum Kelime** değerini değiştirin. Parametreleri güvenli bir şekilde bağlamak için SQL dizesinin içinde `{value}` kullanın veya dinamik bir tanımlayıcıyı tırnak içine almak için `SqlIdent(name)` kullanın. `query<Caption>`, döndürülen sütunların `Caption` ile eşleştiğini doğrular. Boş bırakılabilir sütunlar için `Option<T>` ve satır sırasının önemli olduğu her yerde `ORDER BY` kullanın.
