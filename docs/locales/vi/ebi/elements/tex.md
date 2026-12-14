# Tex

`Tex` trình bày công thức toán học trong một Box. Nó sử dụng [RaTeX](https://github.com/erweixin/RaTeX)
và hỗ trợ [cú pháp KaTeX](https://katex.org/docs/supported).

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

Dùng phần thân đánh dấu nguyên văn cho công thức toán nhiều dòng. Trong chuỗi Ebi, thêm tiền tố
`r` vào chuỗi để giữ nguyên dấu ngoặc nhọn và viết hai dấu gạch chéo ngược cho mỗi dấu gạch chéo ngược LaTeX,
như trong `Tex(r"\\sum_{i=1}^n i")`. Mặc định Ebi dùng kiểu hiển thị khối (display style).
Dấu đô la đơn hoặc `\(…\)` chọn kiểu nội dòng (inline style). Dùng `display=false` để đặt
kiểu nội dòng tường minh. `font_size` đặt cỡ chữ toán học, `color` đặt màu nét của công thức,
và `fill` đặt màu nền của Box. Các tùy chọn của Box như vùng đệm và căn chỉnh
áp dụng cho toàn bộ công thức.

Đặt `font` thành `"math"` (mặc định), `"serif"`, `"sans-serif"`, hoặc `"monospace"`.
`font_weight` chọn mức độ đậm tích hợp gần nhất, với `400` cho chữ thường và
`700` cho chữ đậm. Các thiết lập này áp dụng cho các ký tự toán chưa định kiểu. Các ký hiệu không nằm trong phạm vi hỗ trợ
sẽ dùng kiểu chữ toán học chuẩn, và kiểu chữ đơn cách (monospace) tích hợp chỉ có một mức độ đậm.
Dùng các lệnh như `\mathcal{F}` và `\mathbb{R}` để định kiểu cho từng ký hiệu riêng lẻ.

Dùng `.select(part=...)` để tô sáng một phân đoạn toán học và `.select()` để xóa
vùng tô sáng. Truyền một công thức mới vào `.edit(...)` để thay thế toàn bộ, hoặc thêm
`part=` để thay thế một phân đoạn. `occurrence=2` nhắm tới phân đoạn khớp thứ hai
theo thứ tự trong mã nguồn. Hãy chọn một phân đoạn hoàn chỉnh, chẳng hạn `x^2`, `\alpha`,
hoặc `\frac{1}{2}`. Các thao tác chỉnh sửa giữ các phân đoạn không thay đổi đi cùng nhau khi phương trình
sắp xếp lại bố cục. Dấu ngoặc tự co giãn theo công thức, và nét mực thay thế hiện dần lên sau khi
nét mực cũ mờ dần đi. Một thao tác chỉnh sửa sẽ xóa vùng chọn hiện tại.
