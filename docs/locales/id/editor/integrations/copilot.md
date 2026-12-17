# GitHub Copilot

Shrimply dapat menampilkan saran sebaris GitHub Copilot saat menyunting
[ekspresi properti](../../ebi/expressions.md) dan berkas `.ebi` di tab **Sumber**
pada inspektor klip. Pilih **Pratinjau** untuk melihat animasi dan **Sumber**
untuk kembali ke kode.

## Penyiapan

1. Buka **Pengaturan → Integrasi → GitHub Copilot**.
2. Jika Anda melihat **Pasang**, pilih tombol tersebut untuk mengunduh
   [server bahasa GitHub Copilot](https://github.com/github/copilot-language-server-release#readme)
   mandiri dari npm. Shrimply memverifikasi unduhan tersebut dan memasangnya untuk akun
   pengguna Anda. Anda dapat melewati langkah ini jika Shrimply sudah menemukan
   `copilot-language-server` di `PATH` Anda.
3. Pilih **Masuk** dan masukkan kode perangkat yang ditampilkan di Shrimply pada
   halaman GitHub yang terbuka.

Pemasang mendukung Linux, macOS, dan Windows pada arsitektur x64 dan ARM64.
Pemasang ini berjalan tanpa perlu memasang Node.js, npm, atau Bun.

Shrimply memulihkan sesi masuk yang tersimpan secara otomatis pada peluncuran berikutnya.

## Saran sebaris

Gunakan sakelar **Saran Sebaris** di bawah **GitHub Copilot** untuk mengaktifkan
atau menonaktifkan saran sambil tetap masuk. Saat diaktifkan, Shrimply membagikan
ekspresi aktif dan teks referensi Ebi yang relevan, atau kode sumber berkas Ebi
yang aktif, ke GitHub Copilot.

Saran muncul di akhir baris:

- <kbd>Tab</kbd>: terima saran
- <kbd>Esc</kbd>: abaikan saran
- <kbd>Ctrl+Shift+Space</kbd>: minta saran secara manual
