& {
    $ErrorActionPreference = 'Stop'
    if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitOperatingSystem) {
        throw 'Shrimply requires 64-bit Windows.'
    }

    $catalog = Invoke-RestMethod https://soirihiroka.github.io/shrimply-winget/catalog.json
    $version = $catalog.PSObject.Properties.Name | Sort-Object -Descending | Select-Object -First 1
    if ($version -notmatch '^\d{8}\.\d{6}$') { throw 'Invalid Shrimply catalog version.' }
    $build = $catalog.$version
    if ($build.url -cnotmatch '^https://github\.com/soirihiroka/shrimply/releases/download/dev-[\w.-]+/shrimply-windows-x86_64\.zip$') {
        throw 'Unexpected Shrimply download URL.'
    }

    $root = Join-Path $env:LOCALAPPDATA 'Programs\Shrimply Dev'
    $install = Join-Path $root $version
    $exe = Join-Path $install 'shrimply.exe'

    if (!(Test-Path -LiteralPath $exe -PathType Leaf)) {
        Write-Host "Downloading Shrimply Dev $version..."
        $stage = Join-Path $root ([IO.Path]::GetRandomFileName())
        $zip = Join-Path $stage 'shrimply.zip'
        $app = Join-Path $stage 'app'
        [IO.Directory]::CreateDirectory($stage) | Out-Null
        try {
            $ProgressPreference = 'SilentlyContinue'
            Invoke-WebRequest -UseBasicParsing -Uri $build.url -OutFile $zip
            if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $build.sha256) {
                throw 'Shrimply ZIP checksum mismatch.'
            }
            Expand-Archive -LiteralPath $zip -DestinationPath $app
            if (!(Test-Path -LiteralPath (Join-Path $app 'shrimply.exe') -PathType Leaf)) {
                throw 'The Shrimply ZIP is missing shrimply.exe.'
            }
            [IO.Directory]::Move($app, $install)
        } finally {
            Remove-Item -LiteralPath $stage -Recurse -Force
        }
    }

    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Shrimply Dev.lnk'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.WorkingDirectory = $install
    $shortcut.Save()
    Write-Host "Shrimply Dev $version is ready. Open Shrimply Dev from the Start menu."
}
