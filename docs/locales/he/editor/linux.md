# Linux

## דרישות

- **מערכת הפעלה:** Linux x86-64 (Fedora 44 או מקבילה).
- **GPU:** מנהל התקן Vulkan 1.3, המשתמש ב-NVDEC/NVENC ב-NVIDIA או ב-VA-API ב-AMD (Mesa RADV/RadeonSI) וב-Intel.
- **שמע:** PipeWire או PulseAudio (ALSA לבדו אינו נתמך).
- **מנהל חבילות:** [Flatpak](https://flatpak.org).

## התקנה באמצעות Flatpak

התקינו את Shrimply Tumbleweed (גרסאות מתגלגלות מתוך `main`) עבור חשבון המשתמש שלכם:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

כדי להתקין את Shrimply Dev (גרסאות פיתוח פעילות מתוך `dev`) לצד Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

כדי לעדכן לגרסאות העדכניות ביותר:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### חבילה ידנית

חבילות עצמאיות `shrimply-x86_64.flatpak` (Tumbleweed) ו-`shrimply-dev-x86_64.flatpak` (Dev) זמינות גם ב-[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## בחירת GPU

Shrimply מנסה אוטומטית NVDEC, לאחר מכן VA-API, ולאחר מכן פענוח וידאו בתוכנה.
כדי לבחור מתאם Vulkan מסוים, שנו את **הגדרות ← ביצועים ← התקן האצה** והפעילו
מחדש, או הגדירו `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. הגדירו
`SHRIMPLY_GPU=nvdec` או `SHRIMPLY_GPU=vaapi` כדי לדרוש פענוח בחומרה.

לניקוי רעשים בניתוב קרניים תלת-ממדי במעבדי Intel Xe ומעלה, התקינו את מנהל
ההתקן Level Zero GPU של Intel עבור Open Image Denoise.
