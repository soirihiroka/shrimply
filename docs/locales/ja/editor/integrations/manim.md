# Manim

Shrimply では、[3b1b Manim](https://github.com/3b1b/manim) のシーンをタイムラインに配置できます。シーンはプロジェクトのキャンバスサイズとフレームレートに合わせて、透明な背景でレンダリングされます。

Manim ファイルを実行するには事前の承認が必要です。[ソースの信頼](../integrations.md#source-trust)を参照してください。

Manim シーンはローカルのデスクトッププロジェクトでのみ動作し、共有の [Project Server](../../servers/project-server.md) プロジェクトや [Web エディター](../web.md) には対応していません。Manim はローカルファイルに対して Python を直接実行し、同階層のモジュールや外部アセットをインポートする可能性があるため、共有プロジェクトに追加する前にメディアファイルへレンダリングしてください。

## シーンの作成

Shrimply は固定バージョンの ManimGL を使用します。Windows および Flatpak 環境では、初めて Manim シーンを開く際に Shrimply が Manim 環境をダウンロードし、オフライン利用のためにキャッシュします。Windows では、`UV` 環境変数または `PATH` に `uv` が含まれている場合はそれを使用します。そうでない場合、Shrimply は `uv.exe` をダウンロードして検証し、`%LOCALAPPDATA%\Shrimply\uv` に保存します。

シーンファイルでは `manimlib` をインポートし、少なくとも 1 つの `Scene` サブクラスを定義します。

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

シーンの長さは `play` および `wait` の呼び出しによって決まります。シーンの読み込み後、Shrimply はタイムライン上のアイテムをその長さに更新します。`play` や `wait` の呼び出しがないシーンは、1 枚の静止画フレームになります。

## シーンの読み込みと編集

**メディアを読み込む…** を使って `.py` ファイルをビデオトラックに読み込むか、タイムライン上にドラッグします。アイテムを選択すると、インスペクターで Manim のコントロールが開きます。

ファイル内で複数のシーンクラスが定義されている場合は、**シーン** コントロールでいずれかを選択します。シーンを変更すると、以前に選択されていたシーンのパラメーター値はクリアされます。**アンチエイリアス** を有効にするとエッジが滑らかになりますが、処理に時間がかかります。

Python ソースを編集した後は、Manim インスペクター内の再読み込みボタンをクリックしてシーンを再構築し、シーン一覧とパラメーターを更新します。Python のエラーも同じインスペクターに表示されます。

## インスペクターへのパラメーター公開

`shrimply_manim` は Python の値をインスペクターのコントロールに変換します。各呼び出しは Shrimply で設定された値、または未設定の場合はデフォルト値を返します。`shrimply_manim` はシーンの読み込み時に Shrimply によって提供されるものであり、アップストリームの Manim には含まれていません。

各シーンが自身のコントロールのみを公開するよう、関数は `construct` 内で呼び出してください。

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

### 利用可能なコントロール

| 関数 | インスペクターのコントロール | 主なオプション |
| --- | --- | --- |
| `use_int(default=0)` | 整数フィールド | `min`、`max`、正の `step` |
| `use_float(default=0.0)` | 小数フィールド | `min`、`max`、正の `step` |
| `use_fraction(default=Fraction(0))` | 厳密な小数フィールド | 長さなど、正確さを保つ必要がある値に使用します |
| `use_color(default="blue3")` | カラーピッカー | `#RRGGBB` 形式の値、または `blue1` から `blue5` までの Adwaita カラー（同様に green、yellow、orange、red、purple、brown、light、dark も指定可能） |
| `use_option(options, default=None)` | 選択メニュー | 重複しない空でない文字列シーケンス。`default` を省略した場合は最初の要素がデフォルトになります |
| `use_bool(default=False)` | スイッチ | `True` または `False` |
| `use_string(default="")` | 1 行テキストフィールド | 任意の文字列 |

すべての関数は、キーワード専用の `key` 引数と `label` 引数も受け取ります。`label` はインスペクターに表示される名前です。`key` はプロジェクトに値を保存する際に使用される固定の識別子です。

### パラメーターのガイドライン

* すべてのパラメーターに明示的で一意の `key` を指定してください。自動生成されるキーは呼び出し順に従うため、パラメーターを追加または移動すると、保存された値が誤ったコントロールに割り当てられる可能性があります。
* 別のパラメーターが変更されたときもインスペクターの表示が保たれるよう、呼び出しは条件分岐なしで一定の順序に保ってください。
* キーの型は固定として扱ってください。型を変更する場合は、新しい `key` を選ぶか、インスペクターでパラメーターをリセットしてください。
* シーンがインポートする兄弟モジュール内を含め、モジュールスコープで定義されたパラメーターは、ファイル内のすべてのシーンに表示されます。シーン固有の値は `construct` 内に記述してください。
