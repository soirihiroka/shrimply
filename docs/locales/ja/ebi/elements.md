# 要素

要素（`Element`）は Ebi シーンを構成する視覚的な基本単位です。[XML タグ構文](syntax.md#xml-tag-syntax)または通常の関数呼び出しでインスタンス化し、`Box` の内部に配置して合成したり、属性を[変数とシグナル](variables.md)にバインドしたり、[アニメーション](animation.md)で動きをスケジュールしたりできます。

- [Box とレイアウト](elements/box.md) — フレックスコンテナ、サイズ指定、配置、サーフェスマテリアル、スクロール
- [テキスト](elements/text.md) — スタイル付きテキスト、折り返しルール、フォント、ウェイト
- [図形とアイコン](elements/shapes.md) — `Path` と同梱のベクター `Icon` セット
- [画像とビデオ](elements/media.md) — `<Image>`、`<Video>`、レイヤーごとの GPU `Effect`
- [コード](code.md) — 差分表示、範囲選択、スコープ折りたたみに対応した構文ハイライト付きソースブロック
- [Tex](elements/tex.md) — RaTeX/KaTeX による数式組版とフラグメントアニメーション
- [チャート](elements/charts.md) — 2D/3D 座標軸、曲線、散布図、分布、フロー／ベクトル場
- [Scene3D](elements/scene-3d.md) — 3D ソリッド、メッシュ、変換、カメラ
