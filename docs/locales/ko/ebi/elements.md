# 요소

요소(Element)는 Ebi 씬의 시각적 구성 블록(`Element`)입니다.
[XML 태그 구문](syntax.md#xml-tag-syntax)이나 일반 함수 호출로 인스턴스화하고,
`Box` 안에 조합하며, 속성을 [변수와 시그널](variables.md)에 바인딩하고,
[애니메이션](animation.md)으로 움직임을 예약할 수 있습니다.

- [Box 및 레이아웃](elements/box.md) — flex 컨테이너, 크기 조정, 정렬, 표면 재질 및 스크롤
- [텍스트](elements/text.md) — 스타일이 적용된 텍스트, 줄 바꿈 규칙, 글꼴 및 굵기
- [모양 및 아이콘](elements/shapes.md) — `Path` 및 번들 벡터 `Icon` 세트
- [이미지 및 비디오](elements/media.md) — `<Image>`, `<Video>` 및 레이어별 GPU `Effect`
- [코드](code.md) — diff, 선택 영역 및 스코프 접기를 지원하는 구문 강조 소스 블록
- [Tex](elements/tex.md) — RaTeX/KaTeX 수식 조판 및 조각 애니메이션
- [차트](elements/charts.md) — 2D/3D 축, 곡선, 산점도, 분포 및 흐름/벡터 필드
- [Scene3D](elements/scene-3d.md) — 3D 입체 도형, 메시, 변환 및 카메라
