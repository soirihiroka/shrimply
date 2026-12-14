# Windows

Windows는 현재 커뮤니티 지원을 통해 제공됩니다.

## 요구 사항

* **OS**: Windows 10 이상 (x86_64).
* **GPU**: 최신 NVIDIA 드라이버가 설치된 호환 NVIDIA GPU (Turing부터 Blackwell까지; GTX 900 이상도 작동할 수 있음).

## 설치

### WinGet

[WinGet](https://aka.ms/getwinget)이 설치된 환경의 PowerShell에서 다음을 실행하세요.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

처음 사용할 때는 동일한 Windows 계정으로 관리자 권한 프롬프트를 승인하세요. [설치 스크립트](https://shrimply.pages.dev/install.ps1)는 이 컴퓨터에서 신뢰하기 전에 카탈로그 인증서의 SHA-256을 확인하고 Shrimply 소스를 등록합니다. 그런 다음 WinGet이 계정에 Shrimply Dev를 설치합니다. `shrimply`를 실행하려면 새 터미널을 여세요.

Shrimply Dev를 업데이트하려면 다음을 실행하세요.

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### 포터블 ZIP

[GitHub Releases](https://github.com/soirihiroka/shrimply/releases)에서 Windows ZIP을 다운로드하여 압축을 푼 다음 `shrimply.exe`를 실행하세요.
