# Kurva

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Ubah interpolasi key pertama menjadi `"hold"`. Titik tersebut tetap berada di posisi pertamanya hingga key berikutnya. `"linear"` bergerak dengan laju tetap, sedangkan `"bezier"` melengkung mulus (*ease*) melewati setiap key.

## Nilai dengan keyframe

`Curve<T>` memetakan waktu ke skalar numerik atau `List` numerik berukuran tetap.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` menggunakan stempel waktu yang tepat; `at` menggunakan progres ternormalisasi 0..1. Nilai di luar interval key menahan titik ujung terdekat. Waktu negatif akan gagal.

`animate` menerima `to=` beserta durasi atau `curve=`. Dengan kurva, durasi bawaannya adalah stempel waktu terakhirnya; durasi eksplisit mengatur ulang waktunya (*retime*). `ease` tidak dapat digabungkan dengan `curve`.

## Argumen keyframe

`Keyframe(time: Duration, value: T, ...)` mengembalikan rekaman yang digunakan dalam `Curve(keys=[...])`. Semua key harus memiliki satuan dan panjang `List` yang cocok.

| Argumen | Tipe / bawaan | Arti |
| --- | --- | --- |
| `time` | `Duration`; wajib | Stempel waktu; key pertama adalah nol, waktu berikutnya meningkat secara ketat. |
| `value` | Skalar numerik atau `List` numerik berukuran tetap; wajib | Nilai pada key tersebut. |
| `interpolation` | `"bezier"` (bawaan), `"linear"`, `"hold"` | Bagaimana key ini terhubung ke key berikutnya. |
| `tangents` | `"auto_clamped"` (bawaan), `"auto"`, `"manual"` | Pegangan (*handle*) otomatis dengan/tanpa pembatasan *overshoot*, atau pegangan manual. |
| `handle_in` / `handle_out` | Opsional `{time: Duration, value: T}` | Ofset dari key ini; waktu masuk bernilai non-positif, waktu keluar non-negatif. |

Refleksikan List key untuk menyuntingnya di Shrimply. Kurva mengizinkan 2–4096 key, hingga 256 kanal dan 65.536 komponen key/kanal; durasi terbatas paling lama dua jam. Pegangan harus tetap berurutan di dalam setiap segmen.

## Jalur geometris

`Curve(points=[[0,0], [10,20], [30,20]])` mendefinisikan jalur tanpa jam. `at(progress)` mengambil sampel jarak di sepanjang jalur tersebut; `direction(progress)` mengembalikan garis singgungnya. Animasikan nilai progres skalar untuk mengontrol kecepatan gerak. `sample` bertempo, `duration`, dan `animate(curve=...)` memerlukan keyframe.

Teruskan jalur 2D sebagai target `move_to`. Titik pertama dan terakhirnya menetapkan posisi awal dan akhir elemen. Gunakan dua koordinat `pt` atau dua persentase pada setiap titik, dengan satuan yang sama di seluruh jalur.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Jalur geometris menggunakan pengaturan waktu linear secara bawaan dan menerima `ease=`. Jalur dengan keyframe menggunakan stempel waktu dan pegangan pelonggaran (*easing*) miliknya. Tetapkan `duration=` untuk mengatur ulang waktunya.
