# Shrimply 문서

## 편집기

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [설치](editor/install.md): [Linux](editor/linux.md)에서는 Flatpak, [macOS](editor/macos.md)에서는 Homebrew, [Windows](editor/windows.md)에서는 WinGet, [Android](editor/android.md)에서는 Obtainium으로 설치하거나 [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/)에서 실험적인 [웹](editor/web.md) 빌드를 체험해 보세요(실제 작업에는 권장하지 않음).
- [작업 공간](editor/index.md): 미리 보기, 인스펙터, 미디어 빈, 상황에 따라 자동으로 전환되는 스코프, 오디오 레벨 모니터링.
- [미디어](editor/media.md): 지원 형식, MKV/WebM 리먹싱, Krita, Ebi, 3D 클립 및 자막.
- <span id="build-a-timeline"></span>[타임라인](editor/timeline.md): 트랙, 도구 모음, 드래그 모드, 비트 스냅, 녹음 및 단축키 프리셋.
- [트랜지션](editor/transitions.md): 상단 스트립 핸들, 컷 이음매, 연결 해제 모션 컷, 소스 A/B 미리 보기.
- [모디파이어](editor/effects.md): 벡터 및 래스터 단계, 마스킹, 캐시 베이킹, 키프레임 및 페인트 도구.
- <span id="save-and-export"></span>[내보내기](editor/export.md), [타임라인 상호 운용](editor/interchange.md), [연동](editor/integrations.md)([로컬 AI](editor/integrations/local-ai.md) 및 [Google AI](editor/integrations/google-ai.md) 포함), [CLI](editor/cli.md).

## Ebi

Ebi(Expression-based Interpreter)는 절차적 모션 그래픽과 속성 표현식을 위한
Shrimply의 언어입니다.

- [빠른 시작](ebi/quickstart.md) 및 [문법](ebi/syntax.md): [변수](ebi/variables.md), [함수](ebi/functions.md), [데이터 타입](ebi/types.md).
- [레이아웃](ebi/layout.md): 플렉스 컨테이너, 스타일 유틸리티, 스크롤, [텍스트](ebi/layout/text.md), [코드](ebi/code.md), [수식](ebi/layout/tex.md).
- [색상 및 그라디언트](ebi/graphics.md): 지각적 색상 혼합, 선형 그라디언트, [재질 및 효과](ebi/graphics/materials-and-effects.md), [텍스처](ebi/graphics/textures.md), [셰이더](ebi/graphics/shaders.md).
- [요소](ebi/elements.md) 및 [차트](ebi/charts.md): 패스, 아이콘, 이미지, 비디오, 2D 및 3D 카메라, 플롯.
- [애니메이션](ebi/animation.md), [속성 표현식](ebi/expressions.md), [Ebi CLI](ebi/cli.md), [편집기 설정](ebi/editor-setup.md).

## 서버

- [서버](servers/index.md): 협업 서버 또는 추론 서버를 실행해야 하는 경우.
- [프로젝트 서버](servers/project-server.md): 공유 프로젝트, 리비전 기록, 동기화된 미디어 및 라이브 캡처 릴레이.
- [컴퓨트 서버](servers/compute-server.md): 음성 인식, OCR, SAM 2 분할, 3D 카메라 트래킹 및 비디오 생성.

## 프로젝트

[기여하기](contributing.md) · [라이선스](licenses.md)
