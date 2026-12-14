# Blender

Di desktop, Shrimply menggunakan salinan Blender yang terpasang secara lokal untuk membaca dan
me-render berkas `.blend`. Di macOS, program eksekusi bawaannya adalah
`/Applications/Blender.app/Contents/MacOS/Blender`. Untuk menggunakan pemasangan lain,
atau mengonfigurasi Blender di platform lain, buka menu aplikasi dan pilih
Pengaturan → Integrasi. Di bawah **Blender**, klik **Pilih…** lalu pilih berkas eksekusi Blender. Shrimply memeriksa
berkas eksekusi yang dipilih dan menyimpannya untuk proyek berikutnya.

Blender membaca metadata berkas secara langsung, termasuk berkas `.blend` terkompresi.
Pemasangan Blender yang dikonfigurasi harus mendukung versi berkas tersebut. Impor
akan melaporkan galat jika Blender tidak dapat membuka berkas.

Setelah memilih Blender, impor berkas `.blend` ke trek video dengan
Tambah → Impor Media…, atau seret ke linimasa. Pilih
item tersebut untuk mengatur adegan, lapisan tampilan, kamera, dan pengaturan pratinjau di
inspektor.

Sumber Blender memerlukan persetujuan sebelum inspeksi metadata atau rendering.
Lihat [Kepercayaan sumber](../integrations.md#source-trust) untuk pengaturan kepercayaan berkas dan folder.
