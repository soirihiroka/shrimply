$ErrorActionPreference = 'Stop'
$installer = (Resolve-Path 'crates/application/preferences-core/src/cli-windows.ps1').Path
$root = Join-Path $env:RUNNER_TEMP 'Shrimply [Ebi probe]'
New-Item -ItemType Directory -Path $root | Out-Null
$launcher = Join-Path $root 'shrimply.exe'
$ebi = Join-Path $root 'ebi.exe'
[IO.File]::Copy("$env:SystemRoot\System32\where.exe", $launcher)
$env:SHRIMPLY_CLI_LAUNCHER = $launcher
$env:SHRIMPLY_CLI_ACTION = 'install'
$original = [Environment]::GetEnvironmentVariable('Path', 'User')
try {
    foreach ($attempt in @(1, 2)) {
        $output = & powershell.exe -NoProfile -NonInteractive -File $installer
        if ($LASTEXITCODE -ne 0 -or $output -ine $launcher) { throw "Installation attempt $attempt failed: $output" }
        $alias = Get-Item -LiteralPath $ebi
        if ($alias.LinkType -ne 'HardLink' -or $alias.Target -notcontains $launcher) { throw "Invalid Ebi link: $($alias.LinkType) $($alias.Target)" }
    }
    $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (@($userPath.Split(';') | Where-Object { $_ -ieq $root }).Count -ne 1) { throw "Install PATH is not idempotent: $userPath" }
    Remove-Item -LiteralPath $ebi
    [IO.File]::WriteAllText($ebi, 'existing independent Ebi')
    # Capture the expected diagnostic while retaining its exit status.
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $output = & powershell.exe -NoProfile -NonInteractive -File $installer 2>&1
    $status = $LASTEXITCODE
    $ErrorActionPreference = $previousPreference
    if ($status -eq 0 -or [IO.File]::ReadAllText($ebi) -cne 'existing independent Ebi') { throw "Collision protection failed: $output" }
    Write-Output 'Ebi hard link, idempotent PATH update, and collision handling passed'
} finally {
    [Environment]::SetEnvironmentVariable('Path', $original, 'User')
    Remove-Item -LiteralPath $root -Recurse -Force
}

exit 0
