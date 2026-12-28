# Neovim

השילוב ל-Neovim תומך בקובצי `.ebi` ובקובצי `.sanim` מדור קודם. הוא משתמש ב-Neovim 0.11 ומעלה ובלקוח ה-LSP המובנה שלו.

## הגדרה

שכפלו את המאגר של Shrimply והוסיפו זאת אל `init.lua`, תוך שימוש בנתיב המוחלט לעותק המקומי שלכם.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

מקמו שורות אלה לפני כל פקודה מפורשת של `filetype on` או `filetype plugin indent on` ב-`init.lua`.

התקינו את [Shrimply CLI](../../editor/cli.md) או שימו את `ebi-lsp` העצמאי ב-`PATH`. ראו [הגדרת שרת שפה](language-server.md) עבור פקודת הבנייה העצמאית וערכי פרויקט חיים. פתחו קובץ Ebi והריצו `:checkhealth vim.lsp` כדי לבדוק אם השרת התחבר.

כדי לעקוף את הפקודה, הוסיפו את הקוד הבא לפני `vim.lsp.enable('ebi')`. השמיטו את `--project` ואת הנתיב שלו כדי לאפשר ל-Shrimply לגלות את הפרויקט מכל קובץ שמור.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

עבור קובץ הרצה עצמאי במיקום מותאם אישית, השתמשו ב-`cmd = { '/path/to/ebi-lsp' }`.

## עריכה

חוצצי Ebi משתמשים בהערות `#` ובהזחה של ארבעה רווחים. שרת השפה מספק הדגשה סמנטית ואבחונים. לחצו `K` לריחוף או `Ctrl-X Ctrl-O` במצב Insert להשלמה אוטומטית. השתמשו ב-`:lua vim.lsp.buf.definition()` כדי לקפוץ להגדרה וב-`:lua vim.lsp.buf.format()` כדי לעצב את החוצץ. כדי להציג רמזי טיפוס מוסקים עבור החוצץ הנוכחי, הריצו `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
