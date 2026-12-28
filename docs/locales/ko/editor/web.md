# 웹 (실험적)

웹 편집기는 실험적 기능이며 실제 작업에는 권장하지 않습니다. 실제 프로젝트에는 네이티브 빌드를 사용하세요.

## 요구 사항

- WebGPU, WebCodecs 및 하드웨어 가속이 활성화된 데스크톱 브라우저(Chrome 또는 Edge 등).

## 브라우저에서 열기

[shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/)(Tumbleweed) 또는 [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/)(Dev)를 열면 별도 설치 없이 브라우저에서 Shrimply를 사용해 볼 수 있습니다.

멀티 GPU 시스템에서 외장 또는 내장 GPU를 우선 사용하려면 **설정 → 성능**을 열고 WebGPU 전원 기본 설정(고성능, 브라우저 기본값 또는 저전력)을 변경한 뒤 탭을 새로 고침하세요.

## 프로젝트 저장

- **이 브라우저**(기본값)는 현재 브라우저 프로필에 프로젝트를 저장하므로 다음 방문 시 다시 열 수 있습니다. 사이트 데이터를 삭제하면 브라우저에 저장된 프로젝트가 제거됩니다.
- **로컬 파일**은 기본 파일 액세스를 지원하는 브라우저에서 디스크의 `.shrimp` 파일을 읽고 씁니다.
- **프로젝트 서버**는 **설정 → 서버 → 프로젝트 서버**에서 [프로젝트 서버](../servers/project-server.md)에 연결되어 있을 때 공유 프로젝트를 엽니다.

디스크에 `.shrimp` 백업 사본을 다운로드하려면 **다른 이름으로 저장**을 선택하고, 브라우저나 기기를 바꿀 때 다시 연결할 수 있도록 원본 미디어 파일을 보관해 두세요.

## 데스크톱 전용 기능

- 외부 프로세스 도구([Blender](integrations/blender.md), [Manim](integrations/manim.md), [비자유 코덱](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md), **무음 제거**)는 데스크톱 설치가 필요합니다.
- 브라우저 WebCodecs 비디오 인코더는 투명 비디오 트랙을 내보내지 않습니다(투명도가 필요하면 GIF 또는 APNG를 사용하거나 데스크톱에서 내보내세요).
