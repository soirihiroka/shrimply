# Blender

Di desktop, Shrimply menggunakan pemasangan Blender lokal untuk memeriksa dan
merender berkas `.blend` langsung di linimasa. Sumber Blender memerlukan
persetujuan sebelum pemeriksaan atau rendering; lihat
[Kepercayaan sumber](../integrations.md#source-trust).

Adegan Blender hanya berfungsi di proyek desktop lokal dan tidak kompatibel dengan proyek bersama [Project Server](../../servers/project-server.md) atau [editor web](../web.md). Karena Blender berjalan secara lokal dan file `.blend` dapat bergantung pada tekstur eksternal, pustaka tertaut, dan file lain di luar server proyek, render adegan Blender ke file media sebelum menambahkannya ke proyek bersama.

## Penyiapan

Di macOS, Shrimply memeriksa `/Applications/Blender.app/Contents/MacOS/Blender`
secara bawaan. Untuk memilih pemasangan lain (atau menyiapkan Blender di Linux
dan Windows), buka **Pengaturan → Integrasi**, klik **Pilih…** di bawah Blender,
lalu pilih berkas eksekusi Blender. Versi Blender yang dipilih harus mendukung
berkas `.blend` Anda (termasuk berkas `.blend` terkompresi).

## Menggunakan adegan di linimasa

Seret berkas `.blend` ke trek video atau pilih **Tambah → Impor Media…**. Pilih
klip tersebut untuk memilih adegan, lapisan tampilan, kamera, dan pengaturan
pratinjau di Inspektor.
