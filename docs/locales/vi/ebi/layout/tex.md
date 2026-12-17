# Toán học

`Tex` sắp chữ ký hiệu toán học bên trong một [Box](../layout.md) bằng [RaTeX](https://github.com/erweixin/RaTeX) với [cú pháp KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## Sắp chữ và phông chữ

- Viết LaTeX nhiều dòng trực tiếp trong phần thân XML của `<Tex>...</Tex>`. Khi truyền biểu thức chuỗi, hãy dùng chuỗi thô (`r"..."`) để giữ nguyên dấu ngoặc nhọn và nhân đôi mỗi dấu gạch chéo ngược LaTeX, chẳng hạn như `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` mặc định dùng kiểu hiển thị khối (`display=true`). Bao quanh toán học nội tuyến bằng `$...$` / `\(...\)` hoặc truyền `display=false`.
- `font_size` chỉnh tỷ lệ công thức, `color` đặt màu nét chữ toán học, còn `fill`, `padding` và căn chỉnh cấu hình cho `Box` bao ngoài.
- Đặt `font` thành `"math"` (mặc định), `"serif"`, `"sans-serif"` hoặc `"monospace"`, và `font_weight` thành `400` (thường) hoặc `700` (đậm) cho các ký tự chưa định kiểu. Các lệnh LaTeX tường minh như `\mathcal{F}` và `\mathbb{R}` luôn dùng kiểu chữ ký hiệu riêng của chúng.

## Chọn và chỉnh sửa phân đoạn

- Gọi `equation.select(part=r"\\alpha", color=Color("blue2"))` để tô màu một biểu thức con hoàn chỉnh (như `x^2`, `\alpha` hoặc `\frac{1}{2}`), và `equation.select()` để xóa đánh dấu. Truyền `occurrence=2` để nhắm tới lần xuất hiện thứ hai theo thứ tự mã nguồn.
- Gọi `equation.edit(new_formula)` để thay thế toàn bộ biểu thức, hoặc thêm `part=...` (và tùy chọn `occurrence=...`) để thay một phân đoạn duy nhất. Các phân đoạn không đổi trượt mượt mà sang vị trí mới, dấu phân cách tự đổi kích thước liên tục, nét thay thế hiện dần sau khi nét bị xóa mờ đi, và mọi vùng chọn đang hoạt động sẽ tự động được xóa.

## Khớp số hạng qua các lần chỉnh sửa

Truyền `matches=[{from=..., to=...}]` vào `equation.edit(...)` để chỉ định cách các số hạng tương ứng giữa công thức cũ và mới. Chuỗi thông thường chọn lần xuất hiện đầu tiên; `{part="x", occurrence=2}` chọn một lần xuất hiện cụ thể. Các phân đoạn được khớp ở mỗi phía phải hiển thị, hoàn chỉnh và không chồng chéo:

```ebi-scene
../scenes/tex_matching.ebi
```
