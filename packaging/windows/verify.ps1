$ErrorActionPreference = "Stop"
$ffmpegVersion = (Get-Content (Join-Path $PSScriptRoot "../../external/ffmpeg/RELEASE") -Raw).Trim()

$root = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$packagePrefix = if ($env:SHRIMPLY_RELEASE_CHANNEL -eq "dev") { "shrimply-dev" } else { "shrimply" }
$archive = Join-Path $root "dist/$packagePrefix-windows-x86_64.zip"
$checksum = "$archive.sha256"
$stage = Join-Path $root "dist/$packagePrefix-windows-x86_64"
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$release = Join-Path $target "release"
$dumpbin = (Get-Command dumpbin.exe -ErrorAction Stop).Source
$ffmpegDlls = @(
    "avcodec-63.dll",
    "avdevice-63.dll",
    "avfilter-12.dll",
    "avformat-63.dll",
    "avutil-61.dll",
    "swresample-7.dll",
    "swscale-10.dll",
    "opus.dll"
)
$requiredNotices = @(
    "amd-amf.txt",
    "libvpl.txt",
    "ffmpeg.txt",
    "nv-codec-headers.txt",
    "libogg.txt",
    "libvorbis.txt",
    "libvpx.txt",
    "mp3lame.txt",
    "opus.txt",
    "ffmpeg-build-configuration.txt",
    "PocketSphinx-code.txt",
    "PocketSphinx-model.txt",
    "Rhubarb-Lip-Sync.txt",
    "OpenCV-Vision.txt",
    "Rubber-Band.txt",
    "GTK-Pango-Color.txt",
    "GTK-Pango-Color-NOTICE.txt",
    "Material-Color-Utilities.txt",
    "FunDSP.txt"
)

function Assert-PeX64([string]$path) {
    $headers = & $dumpbin /headers $path 2>&1
    if ($LASTEXITCODE -ne 0 -or !($headers -match "8664 machine \(x64\)")) {
        throw "$path is not an x64 PE binary"
    }
}

function Inspect-Imports([string]$directory) {
    $binaries = Get-ChildItem $directory -Recurse -File | Where-Object {
        $_.Extension -in @(".exe", ".dll")
    }
    if (!$binaries) { throw "No PE binaries found in $directory" }
    $packaged = @{}
    foreach ($binary in $binaries) { $packaged[$binary.Name.ToLowerInvariant()] = $true }
    $external = @{ "nvcuda.dll" = $true }
    foreach ($binary in $binaries) {
        $imports = & $dumpbin /dependents $binary.FullName
        if ($LASTEXITCODE -ne 0) { throw "Could not inspect imports for $($binary.FullName)" }
        foreach ($line in $imports) {
            $dependency = $line.Trim()
            if ($dependency -notmatch '^[A-Za-z0-9_.-]+\.dll$') { continue }
            $name = $dependency.ToLowerInvariant()
            if ($packaged.ContainsKey($name) -or $external.ContainsKey($name)) { continue }
            if ($name -like "api-ms-*.dll" -or $name -like "ext-ms-*.dll") { continue }
            if (Test-Path (Join-Path "$env:SystemRoot\System32" $dependency)) { continue }
            throw "$($binary.FullName) imports missing library $dependency"
        }
    }
}

function Assert-FfmpegPackage([string]$directory) {
    $cli = Join-Path $directory "shrimply-ffmpeg.exe"
    $version = & $cli -version
    if ($LASTEXITCODE -ne 0 -or $version[0] -notmatch "^ffmpeg version $([regex]::Escape($ffmpegVersion))(?:\s|$)") {
        throw "Packaged FFmpeg executable does not report $ffmpegVersion"
    }
    foreach ($name in $ffmpegDlls) {
        if (!(Test-Path (Join-Path $directory $name))) {
            throw "Packaged FFmpeg runtime is missing $name"
        }
    }
    $licenses = Join-Path $directory "licenses"
    foreach ($name in $requiredNotices) {
        if (!(Test-Path (Join-Path $licenses $name))) {
            throw "Packaged dependency notice is missing $name"
        }
    }
    $configuration = Get-Content (Join-Path $licenses "ffmpeg-build-configuration.txt") -Raw
    foreach ($value in @(
        "ffmpeg version $ffmpegVersion",
        "--enable-libopus",
        "--enable-libx264",
        "--enable-libx265",
        "--enable-cuda",
        "--enable-ffnvcodec",
        "--enable-amf",
        "--enable-libvpl",
        "--enable-nvenc",
        "--enable-shared"
    )) {
        if (!$configuration.Contains($value)) {
            throw "Packaged FFmpeg configuration is missing $value"
        }
    }
}

function Use-PackagedRuntime {
    $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
}

function Assert-ArgumentFailures([string]$directory) {
    $launcher = Join-Path $directory "$packagePrefix.exe"
    $previousErrorActionPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        $output = (& $launcher (Join-Path $env:RUNNER_TEMP "missing.shrimp") 2>&1) -join "`n"
        $exitCode = $LASTEXITCODE
        if ($exitCode -ne 1 -or $output -notmatch [regex]::Escape("Project does not exist:")) {
            throw "Launcher did not reject a missing project cleanly (code $exitCode)`n$output"
        }
        $output = (& $launcher first.shrimp second.shrimp 2>&1) -join "`n"
        $exitCode = $LASTEXITCODE
        if ($exitCode -ne 1 -or $output -notmatch [regex]::Escape("usage: shrimply")) {
            throw "Launcher did not reject excess project arguments cleanly (code $exitCode)`n$output"
        }
    } finally {
        $ErrorActionPreference = $previousErrorActionPreference
    }
}

function Assert-NoriStartup([string]$directory) {
    $stdout = Join-Path $env:RUNNER_TEMP "shrimply-windows-startup.stdout"
    $stderr = Join-Path $env:RUNNER_TEMP "shrimply-windows-startup.stderr"
    $process = Start-Process (Join-Path $directory "$packagePrefix.exe") `
        -WorkingDirectory $directory -PassThru `
        -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    Start-Sleep -Seconds 8
    if ($process.HasExited) {
        $output = (Get-Content $stdout, $stderr -ErrorAction SilentlyContinue) -join "`n"
        throw "Launcher exited during Nori startup (code $($process.ExitCode))`n$output"
    }
    if (!$process.CloseMainWindow()) { Stop-Process -Id $process.Id }
    elseif (!$process.WaitForExit(2000)) { Stop-Process -Id $process.Id }
}

Assert-PeX64 (Join-Path $release "shrimply-nori.exe")
if (!(Test-Path $archive) -or !(Test-Path $checksum)) { throw "Windows archive is missing" }
$expected = ((Get-Content $checksum -Raw) -split '\s+')[0]
$actual = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actual -ne $expected) { throw "Windows archive checksum mismatch" }

Inspect-Imports $stage
Assert-FfmpegPackage $stage
Use-PackagedRuntime
Assert-ArgumentFailures $stage
Assert-NoriStartup $stage

$unpacked = Join-Path $env:RUNNER_TEMP "shrimply-windows-unpacked"
if (Test-Path $unpacked) { Remove-Item -Recurse -Force $unpacked }
Expand-Archive $archive $unpacked
Inspect-Imports $unpacked
Assert-FfmpegPackage $unpacked
Assert-ArgumentFailures $unpacked
Assert-NoriStartup $unpacked
exit 0
