# Dari After Effects

Ekspresi After Effects menggunakan JavaScript atau ExtendScript. Ekspresi Shrimply
menggunakan [Ebi](syntax.md). Contoh-contoh di bawah ini menerjemahkan pola yang umum digunakan.

`value` adalah properti sebelum ekspresi dijalankan. `t` adalah waktu klip eksak.
Saat ekspresi memerlukan angka biasa, Ebi menggunakan nilainya dalam detik. Lihat
[Ekspresi Properti](expressions.md) untuk masukan dan fungsi yang tersedia.

## Gerakan berkelanjutan

Ini berputar sebesar 40 derajat per detik:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## Variabel

- `let` mengambil cuplikan nilai saat pengikatan dijalankan. Gunakan untuk nilai yang ingin Anda pertahankan.
- `mut` membuat variabel yang dapat Anda tetapkan ulang nilainya.
- `sig` membuat rumus aktif dalam adegan Ebi. Saat nilai yang menjadi ketergantungannya
  berubah, sinyal menggunakan nilai baru tersebut. Ekspresi properti sudah berjalan
  pada setiap sampel, jadi gunakan `let` dan `mut` dalam ekspresi tersebut. Lihat
  [Pengikatan dan reaktivitas](variables.md#bindings-and-reactivity).

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## Wiggle dan shake

`wiggle(frequency, amount)` bervariasi di sekitar nilai saat ini. Kalikan
waktu dalam detik dengan frekuensi. Skalakan hasil `shake` dengan
jumlah tersebut dan tambahkan ke nilai saat ini.

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

Untuk properti 2D, gunakan nilai seed yang berbeda untuk setiap sumbu.

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Osilasi

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## Memetakan ulang nilai

`lerp` dengan nilai progres yang dibatasi menggantikan `linear`. Ini bergerak dari
0 ke 100 selama dua detik:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## Kondisi

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## Yang tidak dimiliki Shrimply

Tidak ada `thisComp`, `thisLayer`, atau tautan ke properti lain.
Ekspresi tidak dapat membaca keyframe, sehingga `loopIn()`, `loopOut()`, dan
`valueAtTime()` tidak memiliki apa pun untuk dipanggil.

Untuk mengulang klip yang mendukung strategi pengulangan, buka **Opsi → Ulangi** di inspektor
dan atur **Strategi** ke **Ulangi** atau **Ping Pong**.
