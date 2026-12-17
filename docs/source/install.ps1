& {
    $ErrorActionPreference = 'Stop'
    if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitOperatingSystem) {
        throw 'Shrimply requires 64-bit Windows.'
    }
    if (!(Get-Command winget.exe -ErrorAction SilentlyContinue)) {
        throw 'Install or update App Installer from the Microsoft Store to get WinGet.'
    }

    $url = 'https://soirihiroka.github.io/shrimply-winget/'
    $sources = winget.exe source export
    if ($LASTEXITCODE) { throw 'Could not read WinGet sources.' }
    $source = $sources | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object Name -eq shrimply
    if ($source -and ($source.Arg -cne $url -or $source.Type -ne 'Microsoft.PreIndexed.Package')) {
        throw 'A different WinGet source is already named shrimply.'
    }

    if (!$source -or !(Test-Path 'Cert:\LocalMachine\TrustedPeople\824313E51B64C69D1AB2063877510AA2C20D5CA0')) {
        Write-Host 'Approve the administrator prompt to trust the Shrimply catalog certificate and register its WinGet source.'
        $setup = {
            param($url, $addSource, $userSid)
            $ErrorActionPreference = 'Stop'
            if ($addSource -and [Security.Principal.WindowsIdentity]::GetCurrent().User.Value -ne $userSid) {
                throw 'WinGet sources belong to the user who registers them.'
            }
            $cert = Invoke-WebRequest -UseBasicParsing -Uri ($url + 'catalog.cer')
            $stream = $cert.RawContentStream
            $stream.Position = 0
            if ((Get-FileHash -InputStream $stream -Algorithm SHA256).Hash -ne '125eb197b73a3c87c3d6fb0b9525f0c1da6736fe8cd248cd452dbe8a86ad7160') {
                throw 'Shrimply WinGet catalog certificate checksum mismatch.'
            }
            $store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPeople', 'LocalMachine')
            $store.Open('ReadWrite')
            try {
                $store.Add([Security.Cryptography.X509Certificates.X509Certificate2]::new($stream.ToArray()))
            } finally {
                $store.Close()
            }
            if ($addSource) {
                winget.exe source add --name shrimply --arg $url --type Microsoft.PreIndexed.Package
                if ($LASTEXITCODE) { throw 'Could not add the Shrimply WinGet source.' }
            }
        }
        $powershell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
        $userSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
        $command = "& { $setup } '$url' $([int](!$source)) '$userSid'"
        $process = Start-Process $powershell -Verb RunAs -Wait -PassThru -ArgumentList "-NoProfile -Command `"$command`""
        if ($process.ExitCode) { throw 'Shrimply WinGet setup failed. Approve the administrator prompt with the same Windows account.' }
    }

    winget.exe install --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact --scope user
    if ($LASTEXITCODE) { throw "WinGet exited with code $LASTEXITCODE." }
}
