# OpenTimelineIO

Buka linimasa `.otio` biasa (`Timeline.1` / `Stack.1`) dan pilih ukuran kanvas
serta laju bingkai pada dialog impor. Cocokkan dengan pengaturan sekuens asli
untuk mendapatkan pengaturan waktu yang paling mendekati. Lihat [Impor](../import.md#media-handling-on-import) untuk
penanganan MKV dan WebM.

Hanya baris **Didukung** dan **Perkiraan** di bawah ini yang dikonversi; semua
lainnya diabaikan.

| Fitur OTIO | Status | Hasil yang Anda dapatkan |
| --- | --- | --- |
| Nama proyek | Didukung | Diambil dari nama linimasa, dengan nama berkas `.otio` sebagai cadangan. |
| Ukuran kanvas dan laju bingkai | Tidak diimpor | Dipilih dalam dialog impor (skema inti OTIO tidak menyimpannya). |
| Trek video dan audio | Didukung | Urutan trek dan status aktifnya dipertahankan. Jenis trek yang tidak didukung dilewati. |
| Klip dan celah (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Didukung | Posisi potongan mengakumulasikan waktu sumber dan membulatkannya ke kisi bingkai keluaran. Klip yang lebih pendek dari satu bingkai dilewati; celah di akhir mungkin tidak memperpanjang linimasa. |
| Pemangkasan sumber dan timecode media | Didukung | Menggunakan `source_range`, atau `available_range` jika dihilangkan, dengan mengurangkan timecode awal `available_range`. |
| Media lokal (`ExternalReference.1`) | Didukung | Mendukung jalur absolut, jalur relatif terhadap berkas `.otio`, dan URL `file:`. Menggunakan referensi media aktif jika terdapat lebih dari satu. Berkas lokal yang luring tetap menyimpan jalurnya untuk ditautkan ulang. |
| Tumpukan dan trek bersarang | Perkiraan | Menjadi sekuens terlipat yang dapat disunting dengan pemangkasan yang diterapkan. Hanya memutar jenis media yang sesuai dengan trek induk. |
| Dissolve SMPTE (`Transition.1`) | Perkiraan | Menjadi crossfade terpusat di antara klip yang bersentuhan, atau fade masuk/keluar di tepi klip. Offset asimetris diperkirakan dan durasinya dapat dibatasi oleh klip di sebelahnya. |
| Pemutaran kecepatan konstan (`LinearTimeWarp.1`) | Perkiraan | Time warp linear bukan nol yang aktif pada klip berbasis berkas akan mengubah kecepatan pemutaran sambil mempertahankan panjang suntingan. Jika ada lebih dari satu pada satu klip, hanya yang terakhir yang diterapkan. |
| Warna solid Kdenlive (`GeneratorReference.1`) | Didukung | `kdenlive:SolidColor` pada trek video menjadi latar belakang solid Shrimply. |
| Klip yang dinonaktifkan | Tidak diimpor | Dipertahankan sebagai celah. |
| Media hilang, URL jarak jauh, sekuens gambar, dan generator lainnya | Tidak diimpor | Dipertahankan sebagai celah. |
| Bingkai beku (kecepatan nol), speed ramp, dan efek lainnya | Tidak diimpor | Diabaikan. |
| Transisi non-dissolve | Tidak diimpor | Menjadi potongan langsung. |
| Penanda dan timecode awal linimasa | Tidak diimpor | Diabaikan. |
| Bundel OTIO (`.otioz`, `.otiod`) | Tidak diimpor | Tidak diterima; ekspor linimasa `.otio` biasa dengan berkas media terpisah. |
