$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class NativeWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    private delegate bool EnumProc(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] private static extern bool EnumWindows(EnumProc callback, IntPtr data);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr window, StringBuilder title, int capacity);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr window, IntPtr previous, string windowClass, string title);
    [DllImport("user32.dll", EntryPoint="GetWindowLongW")] public static extern int GetStyle(IntPtr window, int style);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Rect rectangle);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rectangle);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);

    public static IntPtr FindVisible(uint process, string title) {
        IntPtr result = IntPtr.Zero;
        EnumWindows((window, data) => {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            if (pid != process || !IsWindowVisible(window)) return true;
            StringBuilder text = new StringBuilder(512);
            GetWindowText(window, text, text.Capacity);
            if (!text.ToString().StartsWith(title, StringComparison.Ordinal)) return true;
            result = window;
            return false;
        }, IntPtr.Zero);
        return result;
    }
}
'@

function Wait-VisibleWindow([System.Diagnostics.Process]$process, [string]$name) {
    for ($attempt = 0; $attempt -lt 80; $attempt++) {
        if ($process.HasExited) { throw "The application exited with code $($process.ExitCode) before showing $name" }
        $handle = [NativeWindow]::FindVisible($process.Id, $name)
        if ($handle -ne [IntPtr]::Zero) { return $handle }
        Start-Sleep -Milliseconds 250
    }
    throw "$name window did not open"
}

function Assert-WindowChrome([IntPtr]$handle, [string]$name) {
    $style = [NativeWindow]::GetStyle($handle, -16)
    if (($style -band 0xC00000) -eq 0xC00000) { throw "$name has a native WS_CAPTION" }
    if (($style -band 0x40000) -eq 0) { throw "$name lost native edge resizing" }
    if ([NativeWindow]::FindWindowEx($handle, [IntPtr]::Zero, '_q_titlebar', $null) -eq [IntPtr]::Zero) {
        throw "$name has no Qt expanded caption buttons"
    }
    Write-Host "$name uses expanded Qt caption buttons and a resizable window without WS_CAPTION"
}

function Save-WindowImage([IntPtr]$handle, [string]$filename) {
    try {
        Add-Type -AssemblyName System.Drawing
        $rect = New-Object 'NativeWindow+Rect'
        if (![NativeWindow]::GetWindowRect($handle, [ref]$rect)) { return }
        $bitmap = New-Object System.Drawing.Bitmap ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bitmap.Size)
            $bitmap.Save((Join-Path $pwd "dist/$filename"), [Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $graphics.Dispose()
            $bitmap.Dispose()
        }
    } catch {
        Write-Warning "Desktop capture unavailable: $_"
    }
}

$package = (Resolve-Path 'dist/shrimply-windows-x86_64').Path
$env:QT_QPA_PLATFORM = 'windows'
$env:QT_QUICK_CONTROLS_STYLE = 'FluentWinUI3'
$env:QT_SCALE_FACTOR = '1.25'
$env:QML_DISABLE_DISK_CACHE = '1'
$env:QT_FORCE_STDERR_LOGGING = '1'
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
Remove-Item Env:QT_PLUGIN_PATH, Env:QML2_IMPORT_PATH, Env:QML_IMPORT_PATH -ErrorAction SilentlyContinue
$stdout = Join-Path $pwd 'dist/shrimply-qt-ui.stdout'
$stderr = Join-Path $pwd 'dist/shrimply-qt-ui.stderr'
$process = Start-Process (Join-Path $package 'shrimply.exe') -WorkingDirectory $package -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
try {
    $launcher = Wait-VisibleWindow $process 'Shrimply'
    Start-Sleep -Milliseconds 600
    Assert-WindowChrome $launcher 'Launcher'
    Save-WindowImage $launcher 'shrimply-launcher.png'
    $rect = New-Object 'NativeWindow+Rect'
    if (![NativeWindow]::GetClientRect($launcher, [ref]$rect)) { throw 'Could not measure launcher content' }
    $scale = [double]$rect.Right / 760.0
    $x = [int](34 * $scale)
    $y = $rect.Bottom - [int](32 * $scale)
    $point = [IntPtr](($y -shl 16) -bor $x)
    [void][NativeWindow]::PostMessage($launcher, 0x0200, [IntPtr]::Zero, $point)
    [void][NativeWindow]::PostMessage($launcher, 0x0201, [IntPtr]1, $point)
    [void][NativeWindow]::PostMessage($launcher, 0x0202, [IntPtr]::Zero, $point)
    $settings = Wait-VisibleWindow $process 'Settings'
    Assert-WindowChrome $settings 'Settings'
    Save-WindowImage $settings 'shrimply-settings.png'
    $qmlErrors = (Get-Content $stderr -Raw -ErrorAction SilentlyContinue)
    if ($qmlErrors -match 'TypeError:|ReferenceError:|is not a type|Cannot assign|QQmlApplicationEngine failed') {
        throw "QML runtime errors found: $qmlErrors"
    }
} catch {
    Get-Content $stderr -ErrorAction SilentlyContinue
    throw
} finally {
    if (!$process.HasExited) { Stop-Process -Id $process.Id }
}
