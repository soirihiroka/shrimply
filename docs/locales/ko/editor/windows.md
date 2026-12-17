# Windows

Windows 빌드는 커뮤니티 지원을 통해 제공됩니다.

## 요구 사항

- **OS:** Windows 10 이상 (x86-64).
- **GPU:** 최신 NVIDIA 드라이버가 설치된 NVIDIA GPU (Turing부터 Blackwell까지; GTX 900 이상도 작동할 수 있음).
- **패키지 관리자:** [WinGet](https://aka.ms/getwinget) (Windows 앱 설치 관리자에 포함).

## WinGet으로 설치

PowerShell에서 설치 스크립트를 실행하여 Shrimply WinGet 소스를 등록하고
Shrimply Dev를 설치하세요:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

처음 설치할 때는 동일한 Windows 계정으로 관리자 권한 프롬프트를 승인한 다음,
새 터미널을 열어 `shrimply`를 사용하세요.

최신 빌드로 업데이트하려면:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### 포터블 아카이브

또는 [GitHub Releases](https://github.com/soirihiroka/shrimply/releases)에서
Windows `.zip` 아카이브를 다운로드해 압축을 풀고 `shrimply.exe`를 실행할 수
있습니다.
