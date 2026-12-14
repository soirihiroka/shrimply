# Jak to działa

Serwer obliczeniowy (`compute-server/src/main.py`) wykonuje zadania uczenia maszynowego (ML) i wizji komputerowej poza procesem edytora przez HTTP, używając ładunków MessagePack oraz strumieniowanych zdarzeń (`queued`, `progress`, `result`, `error`; protokół 4.1).

## Endpointy

| Endpoint | Przeznaczenie | Urządzenie |
| --- | --- | --- |
| `GET /` | Status serwera, wersja protokołu, możliwości, urządzenia Torch oraz obciążenie | — |
| `GET /tts/models`, `/pneuma/models`, `/video-generation/models` | Katalogi dostępnych modeli | — |
| `PUT /compute/device?device=<id>` | Wybór aktywnego urządzenia (`cpu`, `cuda:0`, …) | — |
| `PUT /compute/jobs/{job_id}/heartbeat`, `DELETE /compute/jobs/{job_id}` | Podtrzymywanie i anulowanie zadań (dopasowywane przez nagłówek UUID `Shrimply-Job-ID`) | — |
| `POST /transcriptions` | Zamiana mowy na tekst (Parakeet, Qwen3 ASR, Whisper, Distil-Whisper); indeksy segmentów 16 kHz | CUDA lub CPU |
| `POST /speech` | Zamiana tekstu na mowę (Qwen3 TTS, IndexTTS 2 / 2.5); zwraca plik WAV | CUDA lub CPU |
| `POST /pneuma/conversions` | Konwersja głosu (Pneuma, lokalne wagi `.safetensors`/`.pth`); zwraca plik WAV | CUDA lub CPU |
| `POST /ocr` | Rozpoznawanie tekstu podglądu (`PP-OCRv6-small`) z jednego pliku PNG | CUDA lub CPU |
| `POST /sam2/analyses` | Segmentacja wideo (SAM 2.1) z archiwum klatek | CUDA lub CPU |
| `POST /3dtracking/analyses` | Śledzenie kamery 3D (COLMAP, VGGT-SLAM) z archiwum klatek | COLMAP: CUDA/CPU; VGGT-SLAM: CUDA |
| `POST /video-generations` | Generowanie wideo (MiniMax H3, Wan 2.1 / 2.2) | Tylko CUDA |

## Formaty multimediów i limity

Endpointy dźwięku akceptują zakodowany dźwięk (`{kind: "encoded", data: <bytes>}`, dekodowany przez PyAV/FFmpeg) lub przeplatany dźwięk PCM float32 w formacie little-endian (`{kind: "pcm", data: <bytes>, sample_rate, channels}`). Obrazy używają dekoderów rastrowych Pillow (transponowanych według EXIF do RGB; formaty EPS, PDF, PSD i WMF są odrzucane).

- **Dźwięk:** limit 512 MiB po dekodowaniu; limit przesyłania 512 MiB dla transkrypcji; limit przesyłania 64 MiB dla TTS (maks. 15 s nagrania referencyjnego) oraz konwersji głosu.
- **OCR:** plik PNG o rozmiarze do 64 MiB i maksymalnie 35 389 440 pikseli.
- **Generowanie wideo:** 256 MiB na element referencyjny, 512 MiB łącznie dla multimediów.
- **Archiwa klatek:** maks. 8 GiB na archiwum (SAM 2: klatki 1024×1024, 16 MiB/klatkę; śledzenie 3D: 64 MiB/klatkę JPEG).

Zobacz [Licencje](licenses.md), aby zapoznać się z warunkami licencji AGPL i wag modeli.
