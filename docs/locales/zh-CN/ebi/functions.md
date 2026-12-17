# 函数

为函数指定带类型的参数和返回类型，然后通过名称或 [XML 标签语法](syntax.md#xml-tag-syntax)进行调用。

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

泛型函数支持类型参数默认值（`<T = Data>`）和约束（`<T: Numeric>`）。你可以按声明顺序传递类型实参，也可以按名称指定，例如 `choose<Right = String>(...)`。位置实参须放在具名实参之前。省略的类型实参仍可通过类型推断确定，或使用其声明的默认值。泛型类型别名同样支持具名实参。

## 纯函数与能力

函数默认是纯函数：它们可以读取自身参数、外部不可变的 `let` 值以及纯辅助函数，也可以修改局部临时变量。若要读写外部状态、接收实时信号或执行外部读取，必须在声明上显式标明所需能力：

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` 允许使用可变参数并执行可观察的写入操作。
- `sig` 允许使用实时信号参数和信号返回值。
- `ref` 允许读取外部可变状态/信号状态或外部资源。

能力属于函数类型的一部分（例如 `fn (value: Number): Number` 或 `fn<ref> (): Number`），调用方必须具备并允许其所调用函数所需的全部能力。布尔断言 `assert(condition, message=...)` 与只读数据查询均属于纯操作。

## 信号参数与返回值

普通参数会在调用时对当前值进行采样。使用 `sig` 标记参数与返回类型（并为函数声明 `<sig>` 能力），即可让值保持实时更新：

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

`sig` 参数也接受常量。写作 `: sig List<Number>` 可返回一个实时列表。

## 匿名函数

匿名函数使用相同的带类型参数与返回值语法，并会捕获词法作用域中的绑定：

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 部分应用

向单子句函数传入一个或多个具名实参，同时至少保留一个必需参数未提供，即可创建一个面向其余参数的新函数。Ebi 会立即对已绑定的实参进行类型检查。一旦所有必需参数都已提供，Ebi 就会调用该函数，并使用默认值填充所有省略的可选参数。

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

普通的已绑定实参会在创建偏函数时进行采样，而已绑定的 `sig` 参数则会保持实时更新。偏函数可以作为参数传递、作为返回值返回、存储在记录或列表中，或传递给 [GPU 着色器](graphics/shaders.md)。

## 带守卫的函数子句

函数可以声明多个互斥子句，并通过字符串字面量或数值细化条件进行选择：

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` 是 `Number` 的整数细化类型。比较运算要求单位匹配（例如 `Duration <= 1s`）。各子句的定义域必须在编译期可证明互不重叠——重叠的子句会直接导致编译错误，而不会按源码顺序择一匹配。

## 函数文档

在函数声明正上方连续编写 `#` 或 `##` 注释行，即可为该函数撰写文档。语言服务器会在悬停提示、自动补全和签名帮助中渲染这段 Markdown 摘要。使用 `@param` 描述参数，使用 `@returns` 描述返回值，使用 `@example` 给出示例：

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

在各重载子句上方分别编写文档注释，即可独立说明每个子句。
