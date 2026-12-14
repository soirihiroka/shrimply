# Linux

## דרישות

* Linux ארכיטקטורת x86_64 (Fedora 44 או מקבילה).
* **GPU**: מנהל התקן Vulkan 1.3. פענוח וקידוד וידאו בחומרה משתמשים ב-NVDEC/NVENC ב-NVIDIA וב-VA-API ב-AMD (Mesa RADV/RadeonSI) וב-Intel.
* **שמע**: **PipeWire** או **PulseAudio** (ALSA לבדו אינו נתמך).

## התקנה

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

חבילות Flatpak ידניות (`shrimply-nori-x86_64.flatpak`) זמינות גם ב-[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## בחירת GPU

בחירה אוטומטית מנסה NVDEC, לאחר מכן VA-API, ולאחר מכן פענוח וידאו בתוכנה. כדי לבחור מתאם Vulkan מסוים, הגדירו **הגדרות ← ביצועים ← התקן האצה** והפעילו מחדש, או הגדירו `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. כדי לדרוש מנוע וידאו בחומרה, הגדירו `SHRIMPLY_GPU=nvdec` או `SHRIMPLY_GPU=vaapi`.

לניקוי רעשים בניתוב קרניים תלת-ממדי (ray-tracing denoising) במעבדי Intel Xe ומעלה, התקינו את מנהל ההתקן Level Zero GPU של Intel עבור Open Image Denoise.
