# Syntax

## Statements, blocks, and comments

* Blocks use braces `{ ... }`. Indentation is cosmetic.
* End a statement with a semicolon or a newline where the next token cannot
  continue it. A new line starting with `(` or `[` continues a call or index
  expression; use a semicolon to start a separate statement there.
* Keep a return value on the same line as `return`, or open a parenthesis on
  that line for a multiline value. A bare `return` produces `Unit`.
* Comments begin with `#` outside strings and run to the end of the line (hex
  colors must be quoted: `Color("#3584e4")`). Consecutive `#` or `##` lines
  above a function become [function documentation](functions.md#function-documentation).
* Named arguments and record values use `=` (`wait(duration=1s)`,
  `{ field = value }`). Colons declare types (`name: Type`) and separate
  dictionary entries (`{"key": value}`).
* In signatures, `?` marks an optional argument (`name?: String`).
* `"home" / "user"` joins path segments using the host platform's path rules
  (`"home/user"` on Unix, `home\user` on Windows).

## Conditionals

Use `if ready { ... }` or `if (ready) { ... }`, and chain branches with
`else if`. Use `ready ? 1 : 0` to choose a value; only the selected branch
runs. Nested conditionals such as `a ? 1 : b ? 2 : 3` group as
`a ? 1 : (b ? 2 : 3)`.

## Match statements

Use `match` to branch on a string or enum value. Each `case` has a block, and
only the matching block runs. Enum variants bind payloads with
`case Variant(binding) { ... }`. Use a final `case _` for any remaining values;
for an unrestricted `String`, a fallback is required.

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

## Loops and modules

* `for item in collection { ... }` and `repeat count { ... }` run bounded
  preparation loops. Recursion is rejected.
* `import` resolves modules relative to the current module and checks for
  cycles. Imported modules never play animations automatically.

## XML tag syntax

An XML tag calls any function—built-in [elements](elements.md) or user-defined
[functions](functions.md)—with named arguments. The function can return any
type.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* A bare `active` supplies `true`; omitting a `Bool` argument supplies `false`.
  Use `active={expression}` for a computed value.
* A numeric argument can use `numeric-1`, `numeric--1` for negative values, or
  a unit such as `width-24pt`.
* A string-literal union choice can use `mode-short`. For an unrestricted
  `String`, write `label="Take"`.
* Style utilities map to the same parameter names—for example, `w-24` supplies
  a `width` argument in points.

Nested content between tags is passed as the `children` list. Plain text in an
element list becomes a `Text` element; wrap a string expression in braces
(`{"hello"}`) to pass a `String` value instead. Generic functions infer type
arguments from arguments and children, or accept explicit type arguments on the
tag:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

An inline child function can return a fixed element with animated properties.
Pass those values as `sig` parameters and use them on the child's properties.
