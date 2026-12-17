# 가져오기

데스크톱에서 **프로젝트 열기**를 선택하고 다른 영상 편집기의 프로젝트 또는 타임라인 파일을 고른 다음, 변환된 `.shrimp` 프로젝트를 저장할 위치를 선택하세요. 계속하기 전에 변환 경고를 검토하고 타임라인을 원본 편집본과 대조해 보세요.

## 지원되는 프로젝트 및 타임라인 형식

| 에디터 또는 형식 | 지원 파일 |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

파일 선택기에서 `.fcpxmld` 번들이 폴더로 열리면 그 안의 `Info.fcpxml`을 선택하세요.

## 가져오기 시 미디어 처리

참조된 미디어는 소스 타임라인에 기록된 경로에 그대로 유지하세요(다른 컴퓨터로 프로젝트를 옮길 때는 동일한 상대 폴더 구조를 유지하세요). 변환된 프로젝트를 저장하면 참조된 MKV 및 WebM 소스가 새 `.shrimp` 파일 옆에 무손실로 MP4로 리먹싱되며, 동일한 소스를 참조하는 클립들은 하나의 MP4를 공유합니다. 누락된 MKV 또는 WebM 파일은 변환 전에 원래 편집기에서 다시 연결하세요. 그 밖의 오프라인 파일은 저장된 경로가 유지되므로 Shrimply에서 다시 연결할 수 있습니다.

가져온 타임라인을 터미널에서 렌더링하려면 먼저 에디터에서 열어 `.shrimp`로 저장하세요. [CLI](cli.md#render-a-project)를 참조하세요.
