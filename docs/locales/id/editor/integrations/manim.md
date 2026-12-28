# Manim

Shrimply dapat menempatkan adegan [3b1b Manim](https://github.com/3b1b/manim) ke
linimasa. Adegan di-render sesuai ukuran kanvas dan laju bingkai proyek, dengan
latar belakang transparan.

Berkas Manim memerlukan persetujuan sebelum dijalankan. Lihat [Kepercayaan sumber](../integrations.md#source-trust).

Adegan Manim hanya berfungsi di proyek desktop lokal dan tidak kompatibel dengan proyek bersama [Project Server](../../servers/project-server.md) atau [editor web](../web.md). Karena Manim mengeksekusi Python secara langsung terhadap file lokal dan mungkin mengimpor modul saudara atau aset eksternal, render adegan Manim ke file media sebelum menambahkannya ke proyek bersama.

## Membuat adegan

Shrimply menggunakan versi ManimGL yang ditentukan. Di Windows dan Flatpak, saat pertama
kali Anda membuka adegan Manim, Shrimply mengunduh lingkungan Manim dan
menyimpannya di tembolok untuk penggunaan luring. Windows menggunakan `uv` dari variabel lingkungan `UV`
atau `PATH` Anda jika tersedia. Jika tidak, Shrimply mengunduh dan memverifikasi
`uv.exe` serta menyimpannya di `%LOCALAPPDATA%\Shrimply\uv`.

Berkas adegan mengimpor `manimlib` dan mendefinisikan setidaknya satu subkelas `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Pemanggilan `play` dan `wait` pada adegan menentukan durasinya. Shrimply memperbarui
item linimasa ke durasi tersebut setelah adegan dimuat. Adegan tanpa pemanggilan
`play` atau `wait` menjadi satu bingkai diam.

## Mengimpor dan menyunting adegan

Impor berkas `.py` ke trek video dengan **Impor Media…**, atau seret
ke linimasa. Pilih item tersebut untuk membuka kontrol Manim di inspektor.

Jika berkas mendefinisikan beberapa kelas adegan, pilih salah satu dengan kontrol **Adegan**.
Mengubah adegan akan menghapus nilai parameter dari adegan yang dipilih sebelumnya.
**Anti-aliasing** menghaluskan tepi dan memakan waktu lebih lama.

Setelah menyunting kode sumber Python, klik tombol muat ulang di inspektor Manim
untuk membangun ulang adegan serta menyegarkan daftar adegan dan parameternya. Galat Python
muncul di inspektor yang sama.

## Mengekspos parameter di inspektor

`shrimply_manim` mengubah nilai Python menjadi kontrol inspektor. Setiap pemanggilan
mengembalikan nilai yang diatur di Shrimply, atau nilai bawaan jika belum diatur.
Shrimply menyediakan `shrimply_manim` saat memuat adegan. Modul ini bukan bagian
dari Manim hulu.

Panggil fungsi-fungsi tersebut di dalam `construct` agar setiap adegan hanya mengekspos
kontrolnya sendiri:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Kontrol yang tersedia

| Fungsi | Kontrol inspektor | Opsi berguna |
| --- | --- | --- |
| `use_int(default=0)` | Kolom bilangan bulat | `min`, `max`, dan `step` positif |
| `use_float(default=0.0)` | Kolom desimal | `min`, `max`, dan `step` positif |
| `use_fraction(default=Fraction(0))` | Kolom desimal presisi | Gunakan untuk durasi dan nilai lain yang harus tetap presisi |
| `use_color(default="blue3")` | Pemilih warna | Nilai `#RRGGBB` atau warna Adwaita dari `blue1` hingga `blue5`, demikian pula untuk green, yellow, orange, red, purple, brown, light, dan dark |
| `use_option(options, default=None)` | Menu pilihan | Urutan string unik yang tidak kosong; elemen pertama menjadi bawaan jika `default` tidak disertakan |
| `use_bool(default=False)` | Sakelar | `True` atau `False` |
| `use_string(default="")` | Kolom teks satu baris | String apa saja |

Setiap fungsi juga menerima argumen hanya-kata-kunci `key` dan `label`.
`label` adalah nama yang ditampilkan di inspektor. `key` adalah identitas stabil
yang digunakan untuk menyimpan nilai di dalam proyek.

### Panduan parameter

* Berikan `key` yang eksplisit dan unik untuk setiap parameter. Kunci yang dibuat otomatis mengikuti
  urutan pemanggilan, sehingga menambah atau memindahkan parameter dapat mengaitkan nilai tersimpan ke
  kontrol yang salah.
* Pertahankan pemanggilan tanpa syarat dan dalam urutan yang stabil, agar inspektor tetap
  konsisten saat parameter lain berubah.
* Perlakukan tipe kunci sebagai tetap. Jika tipenya berubah, pilih kunci baru atau atur ulang
  parameter di inspektor.
* Parameter pada cakupan modul, termasuk yang ada di modul saudara yang diimpor adegan,
  akan muncul di setiap adegan dalam berkas. Nilai khusus adegan sebaiknya diletakkan
  di dalam `construct`.
