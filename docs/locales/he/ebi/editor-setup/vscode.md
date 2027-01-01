# VS Code

התוסף של VS Code (`editor/crates/ebi/editors/vscode`) מספק הדגשת תחביר עבור `.ebi` ומתחבר אל `shrimply ebi lsp`. התוסף מושבת בסביבות עבודה לא מהימנות.

## התקנה

בנו והתקינו את קובץ ה-VSIX באופן מקומי:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

התקינו את [Shrimply CLI](../../editor/cli.md) או הציבו את `ebi-lsp` העצמאי ב-`PATH`; ראו [שרת שפה](language-server.md).

## תצורה ועריכה

- לחצו לחיצה כפולה על רמז טיפוס מוטבע מוסק כדי להוסיף את ציון הטיפוס המפורש `: Type`.
- הגדירו את `ebi.server.path` כדי לעקוף את נתיב קובץ ההרצה, או את `ebi.server.arguments` (כגון `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) כדי להצמיד הקשר של פרויקט, ולאחר מכן טענו מחדש את חלון VS Code.
