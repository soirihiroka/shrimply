# VS Code

התוסף של VS Code (`editor/crates/ebi/editors/vscode`) מספק הדגשת תחביר מסוג TextMate עבור `.ebi` ומתחבר אל `shrimply ebi lsp`.

* לחצו לחיצה כפולה על רמז טיפוס מוטבע מוסק כדי להוסיף את ציון הטיפוס המפורש `: Type`.
* הגדירו את `ebi.server.path` כדי לעקוף את נתיב קובץ ההרצה, או את `ebi.server.arguments` (לדוגמה `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) כדי להצמיד הקשר של פרויקט מסוים. טענו מחדש את חלון VS Code לאחר שינוי הגדרות השרת.
* התוסף מושבת בסביבות עבודה לא מהימנות.

כדי לבנות ולהתקין את קובץ ה-VSIX באופן מקומי:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
