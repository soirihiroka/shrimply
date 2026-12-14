# Đồng bộ khẩu hình

`mouth()` khớp khẩu hình miệng của nhân vật với lời nói, sử dụng các hình dạng
miệng từ [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes).

## Sử dụng hình dạng miệng trong biểu thức

`mouth()` sử dụng bản phối tổng (master mix) tại thời điểm hiện tại.
`mouth([1])` sử dụng rãnh âm thanh 1. `mouth([0, 2])` sử dụng các rãnh đó.

Kết quả trả về là một trong các hình dạng sau:

| Hình dạng | Ví dụ | Cách dùng |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Hình dạng miệng Rhubarb A, môi khép kín" width="140"> | Miệng khép kín cho các âm M, B và P. |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Hình dạng miệng Rhubarb B, răng cắn khít" width="140"> | Miệng hơi mở với hàm răng cắn khít, dùng cho hầu hết phụ âm và các âm như “ee”. |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Hình dạng miệng Rhubarb C, mở vừa phải" width="140"> | Miệng mở vừa cho các nguyên âm như “eh” và “ae”. |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Hình dạng miệng Rhubarb D, mở rộng" width="140"> | Miệng mở rộng cho các nguyên âm như “aa”. |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Hình dạng miệng Rhubarb E, hơi tròn môi" width="140"> | Miệng hơi tròn cho các âm như “off” và “bird”. |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Hình dạng miệng Rhubarb F, chu môi" width="140"> | Chu môi cho các âm như “you”, “show” và “way”. |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Hình dạng miệng Rhubarb G, răng trên chạm môi dưới" width="140"> | Răng trên chạm môi dưới cho âm F và V. |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Hình dạng miệng Rhubarb H, lưỡi đặt sau răng trên" width="140"> | Lưỡi nâng lên sau hàm răng trên cho âm L kéo dài. |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Hình dạng miệng Rhubarb X, môi khép thả lỏng" width="140"> | Tư thế nghỉ thả lỏng dùng cho các khoảng lặng khi nói. |

`A` đến `F` là các hình dạng cơ bản. `G`, `H` và `X` là các hình dạng mở rộng
giúp chuyển động mượt hơn khi đồ họa nhân vật có hỗ trợ chúng.

Dùng `match` để ánh xạ hình dạng miệng sang một giá trị thuộc tính. Nhánh `_` xử
lý các hình dạng còn lại.

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

Trong khi bản xem trước vẫn đang phân tích, `mouth()` báo trạng thái đang tải.
Quá trình xuất video sẽ chờ cho đến khi phân tích hoàn tất.

Minh họa hình dạng miệng bởi Daniel Wolf.
