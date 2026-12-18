# התקנת העורך

התקינו את Shrimply באמצעות מנהל החבילות של הפלטפורמה שלכם לעדכונים אוטומטיים,
או נסו את [עורך הווב](https://shrimply.pages.dev/editor/) הניסיוני בדפדפן שלכם (לא מומלץ לעבודה ממשית):

| פלטפורמה | התקנה או פתיחה | דרישות | מנוע GPU ווידאו |
| --- | --- | --- | --- |
| [Linux](linux.md) | Flatpak | Linux x86-64, PipeWire או PulseAudio | Vulkan 1.3 (NVDEC/NVENC ב-NVIDIA, VA-API ב-AMD ו-Intel) |
| [macOS](macos.md) | Homebrew או ZIP | macOS 15 ומעלה, Apple Silicon או Intel | Metal ו-VideoToolbox |
| [Windows](windows.md) | WinGet | Windows 10 ומעלה (x86-64), כרטיס GPU של NVIDIA | Vulkan ו-NVDEC/NVENC |
| [Android](android.md) | Obtainium | Android 13 ומעלה, ARM 64-bit (`arm64-v8a`) | Vulkan 1.1 ו-MediaCodec |
| [Web (ניסיוני)](web.md) | [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) | דפדפן עם WebGPU ו-WebCodecs | WebGPU ו-WebCodecs |
