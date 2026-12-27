# 요소

시각적 요소는 함수나 [XML 태그](syntax.md#xml-tag-syntax)로 호출할 수 있으며,
[시그널](variables.md)에 바인딩하고 [애니메이션](animation.md)으로 예약할 수 있습니다.

- [도형과 아이콘](elements/shapes.md): `Path` 직선 및 호, 부분 스트로크 궤적, `TracedPath` 이동 궤적 및 번들 `Icon` 카탈로그.
- [이미지와 비디오](elements/media.md): `<Image>` 비트맵, SVG 및 텍스처, 선택적 SVG `part`/`exclude` 레이어, `<Video>` 클립 및 `<QrCode>` QR 코드.
- [2D 및 3D 씬](elements/scenes.md): `Scene2D` / `Camera2D`와 `Scene3D` / `Camera3D`, 3D 입체 도형과 메시, 그리고 화면 공간 레이블 투영.

관련 가이드:

- [Box와 레이아웃](layout.md): flex 컨테이너, 스타일 유틸리티, 스크롤, 어태치먼트, [텍스트와 글꼴](layout/text.md), [코드](code.md), [수식(TeX)](layout/tex.md).
- [색상과 그라데이션](graphics.md): 색 공간, 그라데이션, [재질과 효과](graphics/materials-and-effects.md), [텍스처](graphics/textures.md), [GPU 셰이더](graphics/shaders.md).
- [차트와 플롯](charts.md): 2D 및 3D 축, 함수 플롯, 분포, 히트맵, 벡터 또는 유선 필드.
