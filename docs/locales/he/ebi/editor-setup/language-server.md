# שרת שפה

השילובים עבור VS Code, Zed ו-Neovim מחפשים את [Shrimply CLI](../../editor/cli.md) ב-`PATH`, ב-`~/.local/bin/shrimply` ובמיקומי היישומים הסטנדרטיים ב-macOS לפני שהם עוברים ל-`ebi-lsp` העצמאי ב-`PATH`.

## ערכי פרויקט חיים בריחוף

בעת שימוש ב-`shrimply ebi lsp`, ריחוף מעל קלט `reflect(...)` בקובץ `.ebi` שמור מציג את הערך המפוענח עבור כל קליפ תואם בסשנים פעילים של פרויקטי Shrimply. פרויקטים בתיקיות אב מתגלים באופן אוטומטי, או שתוכלו להעביר `--project /path/to/project.shrimplydb` במפורש. שמרו את החוצץ כדי לראות ערכים חיים.

## עורכי LSP אחרים

כל עורך בעל לקוח LSP סטנדרטי מעל stdio יכול להריץ את `shrimply ebi lsp` (או את `ebi-lsp` עצמאי שנבנה באמצעות `make -C editor/crates/ebi lsp-build`).
