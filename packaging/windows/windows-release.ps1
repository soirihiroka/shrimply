[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$VcpkgRoot,
    [Parameter(Mandatory = $true)]
    [string]$InstalledDir,
    [Parameter(Mandatory = $true)]
    [string]$CargoTargetDir,
    [Parameter(Mandatory = $true)]
    [string]$NoriPackage
)

$ErrorActionPreference = "Stop"

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT -or
    ![Environment]::Is64BitOperatingSystem) {
    throw "The Windows release build requires 64-bit Windows"
}

$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
function Resolve-ProjectPath([string]$Path) {
    if ([IO.Path]::IsPathRooted($Path)) {
        return [IO.Path]::GetFullPath($Path)
    }
    return [IO.Path]::GetFullPath((Join-Path $root $Path))
}

$VcpkgRoot = [IO.Path]::GetFullPath($VcpkgRoot)
$InstalledDir = [IO.Path]::GetFullPath($InstalledDir)
$CargoTargetDir = Resolve-ProjectPath $CargoTargetDir
$ffmpegRoot = Join-Path $InstalledDir "x64-windows"
$pkgConfig = Join-Path $ffmpegRoot "tools/pkgconf/pkgconf.exe"

foreach ($path in @(
    (Join-Path $VcpkgRoot ".vcpkg-root"),
    $pkgConfig,
    (Join-Path $ffmpegRoot "share/ffmpeg/vcpkg-cmake-wrapper.cmake")
)) {
    if (!(Test-Path $path)) {
        throw "The isolated Windows dependency tree is missing: $path"
    }
}

$compiler = (Get-Command cl.exe -ErrorAction Stop).Source
$linker = (Get-Command link.exe -ErrorAction Stop).Source
$linkerInfo = (Get-Item -LiteralPath $linker).VersionInfo
if ($linkerInfo.CompanyName -notlike "Microsoft*") {
    throw "MSVC link.exe not found: $linker"
}
$env:VCPKG_ROOT = $VcpkgRoot
$env:VCPKG_INSTALLED_DIR = $InstalledDir
$env:VCPKGRS_DYNAMIC = "1"
$env:FFMPEG_DIR = $ffmpegRoot
$env:PKG_CONFIG = $pkgConfig
$env:PKG_CONFIG_PATH = "$(Join-Path $ffmpegRoot 'lib/pkgconfig');$(Join-Path $ffmpegRoot 'share/pkgconfig')"
$env:PATH = "$(Join-Path $ffmpegRoot 'bin');$env:PATH"
$env:CARGO_TARGET_DIR = $CargoTargetDir
$env:CARGO_TERM_COLOR = "always"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $linker

& (Join-Path $PSScriptRoot "verify-ffmpeg.ps1") -FfmpegRoot $ffmpegRoot -DevelopmentFilesOnly

& $pkgConfig --exists poppler-glib pango pangocairo
if ($LASTEXITCODE -ne 0) {
    throw "The isolated dependency tree is missing required application libraries"
}

function Invoke-Cargo([string[]]$Arguments) {
    & cargo @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "cargo $($Arguments -join ' ') failed with exit code $LASTEXITCODE"
    }
}

Write-Host "MSVC compiler: $compiler"
Write-Host "MSVC linker: $linker"
Write-Host "Windows dependencies: $ffmpegRoot"

Push-Location $root
try {
    Invoke-Cargo @(
        "build", "--release", "--locked",
        "-p", $NoriPackage
    )
} finally {
    Pop-Location
}
