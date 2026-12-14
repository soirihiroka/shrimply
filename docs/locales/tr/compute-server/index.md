# Nasıl Çalışır

Hesaplama sunucusu (`compute-server/src/main.py`), makine öğrenimi ve görüntü işleme iş yüklerini düzenleyici sürecinin dışında, MessagePack yükleri ve akış olayları (`queued`, `progress`, `result`, `error`; protokol 4.1) kullanarak HTTP üzerinden çalıştırır.

## Uç Noktalar

| Uç Nokta | Amaç | Aygıt |
| --- | --- | --- |
| `GET /` | Sunucu durumu, protokol sürümü, yetenekler, Torch aygıtları ve yük | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Kullanılabilir model katalogları | — |
| `PUT /compute/device?device=<id>` | Etkin aygıtı seçme (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | İş canlı tutma (keepalive) ve iptal (`Shrimply-Job-ID` UUID üstbilgisiyle eşleşir) | — |
| `POST /transcriptions` | Konuşmadan metne dönüştürme (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); 16 kHz segment indeksleri | CUDA veya CPU |
| `POST /speech` | Metinden konuşmaya dönüştürme (Qwen3 TTS, IndexTTS 2 / 2.5); WAV döndürür | CUDA veya CPU |
| `POST /pneuma/conversions` | Ses dönüştürme (Pneuma, yerel `.safetensors`/`.pth` ağırlıkları); WAV döndürür | CUDA veya CPU |
| `POST /ocr` | Tek bir PNG'den önizleme metin tanıma (`PP-OCRv6-small`) | CUDA veya CPU |
| `POST /sam2/analyses` | Kare arşivinden video bölümleme (SAM 2.1) | CUDA veya CPU |
| `POST /3dtracking/analyses` | Kare arşivinden 3B kamera takibi (COLMAP, VGGT-SLAM) | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Video oluşturma (MiniMax H3, Wan 2.1 / 2.2) | Yalnızca CUDA |

## Medya biçimleri ve sınırları

Ses uç noktaları, kodlanmış ses (`{kind: "encoded", data: <bytes>}`, PyAV/FFmpeg ile kodu çözülür) veya iç içe geçirilmiş little-endian float32 PCM (`{kind: "pcm", data: <bytes>, sample_rate, channels}`) kabul eder. Görsellerde Pillow raster kod çözücüleri kullanılır (EXIF yönlendirmesine göre RGB'ye dönüştürülür; EPS, PDF, PSD ve WMF reddedilir).

- **Ses:** Kodu çözülmüş 512 MiB sınır; döküm (transkripsiyon) için 512 MiB yükleme sınırı; TTS (en fazla 15 sn referans) ve ses dönüştürme için 64 MiB yükleme sınırı.
- **OCR:** 64 MiB ve 35.389.440 piksele kadar PNG.
- **Video oluşturma:** Referans öğesi başına 256 MiB, toplam medya 512 MiB.
- **Kare arşivleri:** En fazla 8 GiB arşiv (SAM 2: 1024×1024 kareler, 16 MiB/kare; 3B takip: 64 MiB/JPEG kare).

AGPL ve model ağırlığı koşulları için [Lisanslar](licenses.md) sayfasına bakın.
