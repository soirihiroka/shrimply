# 语法

## 语句、代码块与注释

* 代码块使用花括号 `{ ... }`。缩进仅用于美化排版。
* 语句以分号结尾，或在下一个词元无法延续当前语句时以换行结尾。以 `(` 或 `[`
  开头的新行会延续调用或索引表达式；若要在此处开始新语句，请使用分号。
* 请将返回值与 `return` 写在同一行，或在该行打开左括号以表示多行返回值。单独的
  `return` 会产生 `Unit`。
* 注释在字符串之外以 `#` 开头，并一直延续到行尾（十六进制颜色必须加上引号：
  `Color("#3584e4")`）。函数上方连续的 `#` 或 `##` 行会成为
  [函数文档](functions.md#function-documentation)。
* 具名参数和记录值使用 `=`（`wait(duration=1s)`、`{ field = value }`）。冒号
  用于声明类型（`name: Type`）和分隔字典条目（`{"key": value}`）。
* 在签名中，`?` 标记可选参数（`name?: String`）。
* `"home" / "user"` 会根据宿主平台的路径规则拼接路径片段（在 Unix 上为
  `"home/user"`，在 Windows 上为 `home\user`）。

## 条件语句

使用 `if ready { ... }` 或 `if (ready) { ... }`，并使用 `else if` 连接分支。
使用 `ready ? 1 : 0` 选择一个值；只有被选中的分支会执行。诸如
`a ? 1 : b ? 2 : 3` 的嵌套条件按 `a ? 1 : (b ? 2 : 3)` 分组。

## Match 语句

使用 `match` 根据字符串或枚举值进行分支。每个 `case` 都有一个代码块，且只有
匹配的代码块会执行。枚举变体使用 `case Variant(binding) { ... }` 绑定载荷。
使用末尾的 `case _` 匹配任何剩余值；对于未受限的 `String`，必须提供兜底分支。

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

## 循环与模块

* `for item in collection { ... }` 和 `repeat count { ... }` 运行有界准备循环。
  禁止递归。
* `import` 会相对于当前模块解析模块并检查循环依赖。被导入的模块永远不会自动
  播放动画。

## XML 标签语法

XML 标签会使用具名参数调用任意函数——无论是内置[元素](elements.md)还是用户
定义的[函数](functions.md)。该函数可以返回任意类型。

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* 单独的 `active` 提供 `true`；省略 `Bool` 参数则提供 `false`。对于计算值，
  请使用 `active={expression}`。
* 数值参数可以使用 `numeric-1`、表示负数的 `numeric--1`，或带单位的形式，例如
  `width-24pt`。
* 字符串字面量联合选项可以使用 `mode-short`。对于未受限的 `String`，请编写
  `label="Take"`。
* 样式工具属性映射到相同的参数名称——例如，`w-24` 会提供以磅为单位的 `width`
  参数。

标签之间的嵌套内容会作为 `children` 列表传入。元素列表中的纯文本会成为 `Text`
元素；将字符串表达式用花括号括起来（`{"hello"}`）则会改为传入 `String` 值。
泛型函数会根据参数和子元素推断类型参数，或者在标签上接受显式类型参数：

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

内联子函数可以返回一个带有动画属性的固定元素。将这些值作为 `sig` 参数传入，
并在该子元素的属性中使用它们。
