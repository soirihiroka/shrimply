# DataFrame dan SQL

Ebi memungkinkan Anda mengubah daftar rekaman bertipe dengan operasi kolom `DataFrame` maupun SQL tertanam melalui `query<T>`. Keduanya menghasilkan data bertipe yang siap untuk [Bagan](../elements/charts.md).

## DataFrame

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

Ubah **Minimum Frame** untuk menyesuaikan batasannya. Panggil `.to_list()` saat Anda memerlukan baris atau kolom kembali sebagai `List` bertipe.

### Operasi baris dan kolom

| Operasi | Tujuan |
| --- | --- |
| `df["value"]` | Mengekstrak kolom bertipe (`Series`). |
| `df.select(["x", "y"])` | Mempertahankan kolom tertentu. |
| `df[df["value"] > 0]` | Menyaring baris dengan mask boolean yang dibuat dari `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Menambahkan atau mengganti kolom. |
| `df.sort_values("value", ascending=false)` | Mengurutkan baris. |
| `df.head(5)`, `df.tail(5)` | Mengambil baris pertama atau terakhir. |
| `df.groupby("category").agg({value="sum"})` | Mengagregasi baris per grup. |
| `df.merge(other, on="id", how="left")` | Menggabungkan frame pada kolom kunci. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Meringkas kolom. |
| `df["value"].isna()`, `.fillna(0)` | Mendeteksi atau mengganti nilai yang hilang. |
| `df.dropna(subset=["value"])` | Membuang baris dengan nilai yang hilang pada kolom yang dipilih. |

Setiap operasi mengembalikan `DataFrame` baru yang bersifat imutabel. Nama kolom harus berupa literal, dan mask boolean harus berasal dari frame yang disaring.

## Kueri SQL

Gunakan `query<T>` untuk menjalankan SQL terhadap satu atau lebih daftar rekaman bertipe dan mendapatkan kembali `List<T>` yang telah diperiksa:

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

Ubah **Minimum Kata** untuk menyaring baris hasil. Gunakan `{value}` di dalam string SQL untuk mengikat parameter secara aman, atau `SqlIdent(name)` untuk mengutip pengidentifikasi dinamis. `query<Caption>` memvalidasi bahwa kolom yang dikembalikan cocok dengan `Caption`. Gunakan `Option<T>` untuk kolom yang dapat bernilai null (*nullable*) dan `ORDER BY` kapan pun urutan baris penting.
