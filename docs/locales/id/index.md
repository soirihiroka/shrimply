# Dokumentasi Shrimply

## Editor

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Instalasi](editor/install.md): pasang dengan Flatpak di [Linux](editor/linux.md), Homebrew di [macOS](editor/macos.md), WinGet di [Windows](editor/windows.md), Obtainium di [Android](editor/android.md), atau coba versi [Web](editor/web.md) eksperimental di [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (tidak disarankan untuk pekerjaan nyata).
- [Ruang Kerja](editor/index.md): pratinjau, Inspektor, Keranjang Media, scope yang menyesuaikan konteks, dan pemantauan level audio.
- [Media](editor/media.md): format yang didukung, remuxing MKV/WebM, klip Krita, Ebi, 3D, dan takarir.
- <span id="build-a-timeline"></span>[Linimasa](editor/timeline.md): trek, bilah alat, mode seret, penyelarasan klip dengan ketukan, perekaman, dan prasetel pintasan.
- [Transisi](editor/transitions.md): pegangan strip atas, sambungan potongan, potongan gerak tak tertaut, dan pratinjau Sumber A/B.
- [Pengubah](editor/effects.md): tahap vektor dan raster, masking, baking Cache, keyframe, dan alat Lukis.
- <span id="save-and-export"></span>[Ekspor](editor/export.md), [Pertukaran Linimasa](editor/interchange.md), [Integrasi](editor/integrations.md) (termasuk [AI Lokal](editor/integrations/local-ai.md) dan [Google AI](editor/integrations/google-ai.md)), serta [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) adalah bahasa Shrimply untuk grafik gerak
prosedural dan ekspresi properti.

- [Panduan Cepat](ebi/quickstart.md) dan [Sintaks](ebi/syntax.md): [Variabel](ebi/variables.md), [Fungsi](ebi/functions.md), dan [Tipe Data](ebi/types.md).
- [Tata Letak](ebi/layout.md): wadah flex, utilitas gaya, pengguliran, [Teks](ebi/layout/text.md), [Kode](ebi/code.md), dan [Matematika](ebi/layout/tex.md).
- [Warna dan Gradien](ebi/graphics.md): pencampuran warna perseptual, gradien linier, [Material dan Efek](ebi/graphics/materials-and-effects.md), [Tekstur](ebi/graphics/textures.md), dan [Shader](ebi/graphics/shaders.md).
- [Elemen](ebi/elements.md) dan [Bagan](ebi/charts.md): jalur, ikon, gambar, video, kamera 2D dan 3D, serta plot.
- [Animasi](ebi/animation.md), [Ekspresi Properti](ebi/expressions.md), [Ebi CLI](ebi/cli.md), dan [Penyiapan Editor](ebi/editor-setup.md).

## Server

- [Server](servers/index.md): kapan perlu menjalankan server kolaborasi atau inferensi.
- [Server Proyek](servers/project-server.md): proyek bersama, riwayat revisi, media tersinkronisasi, dan relai tangkapan langsung.
- [Server Komputasi](servers/compute-server.md): pemrosesan suara, OCR, segmentasi SAM 2, pelacakan kamera 3D, dan pembuatan video.

## Proyek

[Berkontribusi](contributing.md) · [Lisensi](licenses.md)
