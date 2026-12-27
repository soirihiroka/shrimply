# OpenTimelineIO

Shrimply mengimpor dan mengekspor linimasa `.otio` biasa (`Timeline.1` /
`Stack.1`). Saat impor, pilih ukuran kanvas dan laju bingkai pada dialog impor
(cocokkan dengan pengaturan sekuens asli untuk mendapatkan pengaturan waktu yang
paling mendekati). Lihat
[Pertukaran Linimasa](../interchange.md#media-handling) untuk penanganan jalur
media dan MKV/WebM.

Hanya baris **Didukung** dan **Perkiraan** yang ditransfer; selebihnya
diabaikan.

| Fitur OTIO | Impor | Ekspor | Catatan |
| --- | --- | --- | --- |
| Nama proyek | Didukung | Didukung | Disimpan sebagai nama linimasa (impor kembali menggunakan nama berkas `.otio` jika tidak ada). |
| Ukuran kanvas dan laju bingkai | Tidak diimpor | Perkiraan | Inti OTIO tidak menyimpan ukuran kanvas; ekspor menulis laju bingkai proyek ke dalam nilai `RationalTime.1`, dan impor memungkinkan Anda memilih ukuran kanvas serta laju bingkai. |
| Trek video dan audio | Didukung | Didukung | Urutan trek, status aktif, dan metadata penguatan trek Shrimply ditransfer di kedua arah. |
| Klip, klip nonaktif, dan celah (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Didukung | Didukung | Potongan, pemangkasan, status nonaktif, dan celah ditransfer dengan bersih. Impor menyejajarkan ke kisi bingkai keluaran dan melewati klip yang lebih pendek dari satu bingkai. |
| Pemangkasan sumber dan timecode media | Didukung | Didukung | Menggunakan `source_range` dan `available_range`. |
| Media lokal (`ExternalReference.1`) | Didukung | Didukung | Mendukung jalur absolut, jalur relatif, dan URL `file:`. Berkas lokal luring tetap menyimpan jalurnya untuk ditautkan ulang saat impor. |
| Tumpukan dan trek bersarang | Perkiraan | Perkiraan | Sekuens terlipat ditransfer sebagai simpul `Stack.1` bersarang dengan pemangkasan diterapkan. |
| Transisi (`Transition.1`) | Perkiraan | Perkiraan | Dissolve (`SMPTE_Dissolve`), transisi bernama (`Custom_Transition`), dan fade tepi ditransfer di antara klip yang bersentuhan atau di tepi klip. |
| Kecepatan konstan, mundur, dan beku (`LinearTimeWarp.1`, `FreezeFrame.1`) | Perkiraan | Didukung | Kecepatan konstan, pemutaran mundur, dan bingkai beku ditransfer melalui efek waktu standar OTIO. |
| Generator (`GeneratorReference.1`) | Perkiraan | Perkiraan | Warna solid (`kdenlive:SolidColor`), bilah SMPTE (`SMPTEBars`), derau putih (`WhiteNoise`), dan teks Shrimply (`shrimply:Text`) ditransfer di kedua arah. |
| Penanda klip dan linimasa (`Marker.2`) | Perkiraan | Perkiraan | Penanda klip menempel pada klip; komentar linimasa ditransfer sebagai penanda tingkat tumpukan beserta nama warna. |
| Metadata klip Shrimply | Perkiraan | Perkiraan | Opasitas statis, mode campuran, penguatan, pan, dan indeks aliran mengalami round-trip melalui `metadata.shrimply`. |
| Transformasi, pangkas, keyframe, efek visual/audio, dan takarir | Tidak diimpor | Tidak diekspor | Diabaikan; gunakan [Final Cut Pro XML](final-cut-pro.md), [Kdenlive](kdenlive.md), atau [FCP7 XML](premiere.md) untuk efek dan keyframe. |
| Bundel OTIO (`.otioz`, `.otiod`) | Tidak diimpor | Tidak diekspor | Hanya berkas `.otio` biasa dengan media lokal terpisah. |
