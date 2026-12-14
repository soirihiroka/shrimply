# Ebi Presenter

Buka dek salindia 2D terbatas secara langsung dengan `ebi-presenter deck.ebi`.

* Pemutaran dimulai saat dibuka dan dijeda pada pemberhentian `page()` pertama.
* <kbd>Right</kbd>, <kbd>Page Down</kbd>, atau <kbd>Space</kbd> maju ke pemberhentian berikutnya.
* <kbd>Left</kbd> atau <kbd>Page Up</kbd> melompat kembali ke pemberhentian sebelumnya (atau kembali ke
  pemberhentian terakhir yang dicapai selama transisi).
* <kbd>F11</kbd> mengalihkan layar penuh; <kbd>Escape</kbd> keluar dari layar penuh.

Letakkan `page()` dalam urutan animasi luar di mana pun pemutaran harus
dijeda. Presenter juga berhenti di akhir setiap animasi setelah `page()`
terakhir. Rendering Ebi biasa memperlakukan `page()` sebagai durasi nol. Gunakan
`wait(duration)` untuk jeda berwaktu. Lapisan tetap bertahan lintas halaman, jadi sembunyikan atau
animasikan keluar elemen-elemen sebelumnya saat maju.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Arsip rilis

Tag yang diawali dengan `ebi-presenter-v` menerbitkan arsip rilis ke GitHub
Releases:

* **Linux (x86_64)** menargetkan Ubuntu 26.04 dengan Vulkan serta Wayland atau X11.
* **macOS (Apple Silicon)**: menyertakan pustaka asli di `lib/`; simpan direktori
  tersebut di samping file eksekusi.
