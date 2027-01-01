# Presenter

Pratinjau web Ebi otomatis membuka animasi berdurasi terbatas dengan jeda `page()` sebagai presentasi. Gunakan panah untuk berpindah halaman dan ikon empat sudut untuk masuk atau keluar dari layar penuh.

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

```ebi-scene
scenes/presenter.ebi
```

Dari CLI, render satu pemberhentian dengan `ebi render deck.ebi --page 1 --output slide.png`, atau ekspor setiap halaman dalam satu kali jalan dengan `ebi pages deck.ebi --output slides/`.
