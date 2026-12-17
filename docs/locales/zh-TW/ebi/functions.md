# 函式

為函式指定具型別的參數與回傳型別後，即可依名稱或使用 [XML 標籤語法](syntax.md#xml-tag-syntax)呼叫它。

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

泛型函式支援型別參數預設值（`<T = Data>`）與約束（`<T: Numeric>`）。你可以依宣告順序傳入型別引數，或以名稱指定，例如 `choose<Right = String>(...)`。位置引數須位於具名引數之前。省略的型別引數仍可被推論或使用其宣告的預設值。泛型型別別名也接受具名引數。

## 純函式與能力

函式預設為純函式（pure）：它們可以讀取自己的引數、不可變的外部 `let` 值與純輔助函式，並能變動區域暫存變數。若要讀取或寫入外部狀態、接收即時訊號（live signal），或執行外部讀取，則必須在宣告中明確指定能力（capability）：

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` 允許使用可變參數與可觀察的寫入操作。
- `sig` 允許使用即時訊號參數與訊號回傳值。
- `ref` 允許讀取外部可變／訊號狀態或外部資源。

能力是函式型別的一部分（例如 `fn (value: Number): Number` 或 `fn<ref> (): Number`），且呼叫端必須允許其所呼叫之函式所需的每一項能力。布林的 `assert(condition, message=...)` 與唯讀資料查詢皆為純操作。

## 訊號參數與回傳值

一般參數會在呼叫時取樣當下的值。若要讓值保持即時更新，請在參數與回傳型別加上 `sig` 標記（並為函式加上 `<sig>` 能力）：

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

`sig` 參數也接受常數。寫作 `: sig List<Number>` 即可回傳即時串列。

## 匿名函式

匿名函式使用相同的具型別參數與回傳語法，並會擷取詞法繫結（lexical binding）：

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 部分套用

對單一子句函式提供一或多個具名引數，同時保留至少一個必要引數未指定，即可建立一個接收其餘參數的新函式。Ebi 會立即對已繫結的引數進行型別檢查。一旦所有必要引數皆已提供，Ebi 便會呼叫該函式，並以預設值填入任何省略的選用參數。

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

一般已繫結引數會在建立部分函式時取樣，而已繫結的 `sig` 參數則會保持即時更新。部分函式可作為引數傳遞、回傳、儲存於記錄或串列中，或傳遞給 [GPU 著色器](graphics/shaders.md)。

## 守衛函式子句

函式可以宣告多個互不相交的子句，並透過字串常值或數值精化（numeric refinement）來選擇：

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` 是 `Number` 的整數精化型別。比較運算需要相符的單位（例如 `Duration <= 1s`）。各子句的定義域必須可證明互不相交——重疊的子句會直接產生編譯錯誤，而非依原始碼順序解析。

## 函式文件

直接在函式宣告上方加上連續的 `#` 或 `##` 註解行即可為其撰寫文件。語言伺服器會在懸停提示、自動完成與簽章說明中算繪該 Markdown 摘要。使用 `@param` 說明參數、`@returns` 說明回傳結果，以及 `@example` 提供範例：

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

在各多載子句上方分別撰寫文件註解，即可個別說明每個子句。
