# 가져오기

데스크톱에서 **프로젝트 열기**를 선택하고 프로젝트 또는 타임라인 파일을 고른 다음,
변환된 `.shrimp` 프로젝트를 저장할 위치를 선택하세요. 계속하기 전에 가져오기 경고를 확인하고
변환된 편집 내용을 원본과 비교해 보세요.

## 지원되는 프로젝트 형식

| 에디터 또는 형식 | 파일 |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

파일 선택기에서 `.fcpxmld` 번들이 폴더로 표시되면 그 안의 `Info.fcpxml`을 여세요.

## 가져오기 시 미디어 처리

참조된 미디어는 소스 타임라인의 경로에 그대로 유지하세요. 가져온 프로젝트를 저장하면
리먹싱된 MKV 및 WebM 미디어가 새 `.shrimp` 파일 옆에 MP4로 기록됩니다.
동일한 소스를 공유하는 클립은 하나의 MP4를 공유합니다. 누락된 MKV 또는 WebM 파일은
가져오기 전에 다시 연결하세요. 그 외의 누락된 파일은 Shrimply에서 다시 연결할 수 있도록
연결된 상태로 유지됩니다.

가져온 타임라인을 터미널에서 렌더링하려면 먼저 에디터에서 열어 `.shrimp`로 저장하세요.
[CLI](cli.md#render-a-project)를 참조하세요.

## VEGAS Pro

미디어의 상대 경로를 유지한 채 원본 `.veg` 파일을 엽니다. Shrimply는 트랙, 컷, 트리밍 지점, 그룹을 가져오고 마커를 댓글로 변환합니다. 재생 속도와 페이드를 확인하세요. 유지할 제목, 생성 미디어, 중첩 프로젝트, 효과는 가져오기 전에 VEGAS에서 렌더링하세요.
