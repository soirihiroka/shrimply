# Manim

Shrimply, zaman çizelgesine bir [3b1b Manim](https://github.com/3b1b/manim) sahnesi yerleştirebilir. Sahne, proje tuval boyutunda ve kare hızında, şeffaf bir arka planla işlenir.

Manim dosyaları çalıştırılmadan önce onay gerektirir. [Kaynak güveni](../integrations.md#source-trust) bölümüne bakın.

Manim sahneleri yalnızca yerel masaüstü projelerinde çalışır ve paylaşılan [Project Server](../../servers/project-server.md) projeleriyle veya [web düzenleyiciyle](../web.md) uyumlu değildir. Manim, Python'ı doğrudan yerel dosyalar üzerinde çalıştırdığından ve kardeş modülleri veya harici varlıkları içe aktarabileceğinden, paylaşılan bir projeye eklemeden önce Manim sahnelerini medya dosyalarına işleyin.

## Sahne oluşturma

Shrimply, ManimGL'nin sabitlenmiş bir sürümünü kullanır. Windows ve Flatpak'ta, bir Manim sahnesini ilk kez açtığınızda Shrimply, Manim ortamını indirir ve çevrimdışı kullanım için önbelleğe alır. Windows, kullanılabilir olduğunda `UV` ortam değişkeninden veya `PATH` üzerinden `uv` aracını kullanır. Aksi takdirde Shrimply `uv.exe` dosyasını indirip doğrular ve `%LOCALAPPDATA%\Shrimply\uv` konumunda saklar.

Sahne dosyaları `manimlib` modülünü içe aktarır ve en az bir `Scene` alt sınıfı tanımlar.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Sahnenin `play` ve `wait` çağrıları süresini belirler. Sahne yüklendikten sonra Shrimply zaman çizelgesi öğesini bu süreye günceller. Hiç `play` veya `wait` çağrısı olmayan bir sahne tek bir hareketsiz kare olur.

## Sahneyi içe aktarma ve düzenleme

`.py` dosyasını **Medya İçe Aktar…** ile bir video parçasına aktarın veya zaman çizelgesine sürükleyin. Denetçide Manim denetimlerini açmak için öğeyi seçin.

Dosya birden fazla sahne sınıfı tanımlıyorsa **Sahne** denetimiyle birini seçin. Sahneyi değiştirmek, önceden seçilmiş sahnedeki parametre değerlerini temizler. **Kenar Yumuşatma** kenarları pürüzsüzleştirir ancak daha uzun sürer.

Python kaynağını düzenledikten sonra, sahneyi yeniden derlemek ve sahne listesi ile parametrelerini yenilemek için Manim denetçisindeki yeniden yükle düğmesine tıklayın. Python hataları aynı denetçide görünür.

## Denetçide parametreleri kullanıma sunma

`shrimply_manim`, Python değerlerini denetçi denetimlerine dönüştürür. Her çağrı, Shrimply'de ayarlanan değeri veya henüz ayarlanmamışsa varsayılan değeri döndürür. Shrimply, sahneyi yüklerken `shrimply_manim` modülünü sağlar. Bu modül yukarı akış (upstream) Manim'in bir parçası değildir.

Her sahnenin yalnızca kendi denetimlerini sunması için işlevleri `construct` içinde çağırın:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Kullanılabilir denetimler

| İşlev | Denetçi denetimi | Kullanışlı seçenekler |
| --- | --- | --- |
| `use_int(default=0)` | Tamsayı alanı | `min`, `max` ve pozitif `step` |
| `use_float(default=0.0)` | Ondalık sayı alanı | `min`, `max` ve pozitif `step` |
| `use_fraction(default=Fraction(0))` | Kesin ondalık sayı alanı | Süreler ve kesin kalması gereken diğer değerler için kullanın |
| `use_color(default="blue3")` | Renk seçici | Bir `#RRGGBB` değeri veya `blue1` ile `blue5` arası bir Adwaita rengi; aynı şekilde green, yellow, orange, red, purple, brown, light ve dark için de geçerlidir |
| `use_option(options, default=None)` | Seçim menüsü | Benzersiz dizelerden oluşan boş olmayan bir dizi; `default` belirtilmediğinde ilk öğe varsayılan olur |
| `use_bool(default=False)` | Anahtar | `True` veya `False` |
| `use_string(default="")` | Tek satırlı metin alanı | Herhangi bir dize |

Her işlev ayrıca yalnızca anahtar sözcükle belirtilen `key` ve `label` argümanlarını da kabul eder. `label`, denetçide gösterilen addır. `key`, değeri projeye kaydetmek için kullanılan kararlı kimliktir.

### Parametre yönergeleri

* Her parametreye açık ve benzersiz bir `key` verin. Otomatik oluşturulan bir anahtar çağrı sırasını izler; bu nedenle bir parametre eklemek veya taşımak kayıtlı bir değeri yanlış denetime bağlayabilir.
* Başka bir parametre değiştiğinde denetçinin sabit kalması için çağrıları koşulsuz ve kararlı bir sırada tutun.
* Bir anahtarın türünü sabit olarak ele alın. Tür değişirse yeni bir anahtar seçin veya denetçide parametreyi sıfırlayın.
* Sahnenin içe aktardığı kardeş bir modüldekiler de dahil olmak üzere modül kapsamındaki bir parametre, dosyadaki her sahnede görünür. Sahneye özgü değerler `construct` içinde yer almalıdır.
