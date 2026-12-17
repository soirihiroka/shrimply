# Mã nguồn

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```


Truyền mã nội tuyến dưới dạng phần thân XML thuần hoặc `code={source}` kèm `lang="..."`, hoặc tải tệp tương đối với cảnh bằng `src="file.py"`. Kích thước cố định cho phép bạn [cuộn](layout.md#overflow-and-scrolling) hoặc [ngắt dòng dài](layout/text.md#wrapping-and-whitespace); xem [Văn bản và Phông chữ](layout/text.md#text-editing-and-cursors) để biết các tùy chọn của `TextCursor`.

Các ngôn ngữ tích hợp sẵn: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL và văn bản thuần.

## Áp bản vá và chỉnh sửa

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Thay thế toàn bộ khối (`code.edit`), một phạm vi đã chọn (`selection.edit`), hoặc áp dụng bản diff hợp nhất (`code.patch`, truyền `src="..."` để đọc từ đĩa và `file="..."` cho các bản diff nhiều tệp).
- `"type"` xóa lùi về điểm khác biệt đầu tiên rồi gõ nội dung thay thế; `"morph"` dịch chuyển các token được giữ lại và làm mờ chuyển tiếp phần văn bản thêm hoặc xóa.
- `edit` mặc định kéo dài `0s`; `patch` mặc định kéo dài `300ms` với `ease="spring"`.

## Chọn phạm vi

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` yêu cầu một kết quả khớp duy nhất (`occurrence` giúp phân biệt); `ranges` trả về mọi kết quả khớp. Số dòng, cột, ký tự và thứ tự xuất hiện đều bắt đầu từ 1 (`end_line` bao gồm cả dòng đó). Hãy truy vấn lại các phạm vi sau khi áp dụng `patch`.

| Bộ chọn | Đối tượng khớp |
| --- | --- |
| `name="WorkQueue.push"` | Khai báo theo tên đầy đủ hoặc tên ngắn duy nhất. |
| `level=2` | Độ sâu trong cây cú pháp. |
| `line=24, end_line=28` | Khoảng dòng bao gồm hai đầu. |
| `line=24, column=8, length=5` | Đoạn trong một dòng. |
| `character=120, length=8` | Vị trí ký tự toàn cục và độ dài. |
| `regex=r"return [0-9]+", occurrence=2` | Kết quả khớp biểu thức chính quy. |
| `within=code.range(name="WorkQueue")` | Giới hạn một bộ chọn khác trong phạm vi bao ngoài. |

## Thu gọn và định kiểu

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

- `fold` và `unfold` mặc định kéo dài `100ms` (tác động lên phạm vi trong cùng chứa `selection`).
- `CodeStyle` thiết lập `fill`, `background`, `opacity`, `bold`, `italic`, `underline` và `strike`; `CodeTheme` cấu hình quy tắc bắt nhóm cú pháp, màu `selection`, `selection_radius` và `inactive_opacity`; `CodeSpan` ghi đè các phạm vi tường minh.
- `code.select()` xóa phần tô sáng; `code.style(spans=[])` xóa các ghi đè đoạn.
