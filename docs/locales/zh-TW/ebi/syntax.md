# 語法

## 陳述式、區塊與註解

* 區塊使用大括號 `{ ... }`。縮排僅用於美化排版。
* 陳述式以分號結尾，或在下一個語彙單元無法接續該陳述式時以換行結尾。以 `(` 或 `[` 開頭的新行會延續呼叫或索引運算式；若要在此開始新的獨立陳述式，請使用分號。
* 回傳值必須與 `return` 寫在同一行，或是在該行開啟左括號以換行書寫多行回傳值。單獨的 `return` 會產生 `Unit`。
* 字串之外的 `#` 會開啟註解，一路延伸到該行結尾（十六進位色碼必須加上引號：`Color("#3584e4")`）。函式上方連續的 `#` 或 `##` 行會成為[函式說明文件](functions.md#function-documentation)。
* 具名引數與紀錄（record）值使用 `=`（`wait(duration=1s)`、`{ field = value }`）。冒號用於宣告型別（`name: Type`）以及分隔字典項目（`{"key": value}`）。
* 在函式簽章中，`?` 表示選填引數（`name?: String`）。
* `"home" / "user"` 會依據主機平台的路徑規則串接路徑片段（在 Unix 上為 `"home/user"`，在 Windows 上為 `home\user`）。

## 條件式

使用 `if ready { ... }` 或 `if (ready) { ... }`，並以 `else if` 串接分支。使用 `ready ? 1 : 0` 來選取值；只有被選中的分支會執行。巢狀條件運算式（例如 `a ? 1 : b ? 2 : 3`）會結合為 `a ? 1 : (b ? 2 : 3)`。

## Match 陳述式

使用 `match` 依據字串或列舉（enum）值進行分支。每個 `case` 都有一個區塊，且只有符合的區塊會執行。列舉變體使用 `case Variant(binding) { ... }` 來繫結承載資料（payload）。在最後使用 `case _` 來處理其餘的值；對於未受限制的 `String`，必須提供預設分支（fallback）。

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## 迴圈與模組

* `for item in collection { ... }` 與 `repeat count { ... }` 會執行有界限的前置準備迴圈。不允許遞迴。
* `import` 會相對於目前模組解析模組路徑並檢查循環相依。匯入的模組永遠不會自動播放動畫。

## XML 標籤語法

XML 標籤可用具名引數呼叫任何函式——無論是內建的[元素](elements.md)或使用者自訂的[函式](functions.md)。該函式可回傳任何型別。

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* 單獨寫出 `active` 會傳入 `true`；省略 `Bool` 引數則會傳入 `false`。若要傳入計算出的值，請使用 `active={expression}`。
* 數值引數可使用 `numeric-1`、負數可使用 `numeric--1`，或搭配單位使用，例如 `width-24pt`。
* 字串字面值聯集選項可使用 `mode-short`。對於未受限制的 `String`，請寫為 `label="Take"`。
* 樣式工具語法會對應到相同的參數名稱——例如，`w-24` 會以點（pt）為單位傳入 `width` 引數。

標籤之間的巢狀內容會作為 `children` 清單傳入。元素清單中的純文字會變成 `Text` 元素；若要改為傳入 `String` 值，請將字串運算式包在大括號中（`{"hello"}`）。泛型函式會從引數與子元素推斷型別引數，或可在標籤上明確指定型別引數：

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

行內子函式可以回傳具有動畫屬性的固定元素。請將這些值作為 `sig` 參數傳遞，並套用到子元素的屬性上。
