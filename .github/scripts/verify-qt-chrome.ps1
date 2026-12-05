$ErrorActionPreference = 'Stop'
$env:QT_SCALE_FACTOR = '1.25'
$env:QT_QPA_PLATFORM = 'windows'
$env:QT_QUICK_BACKEND = 'software'
$env:QT_QUICK_CONTROLS_STYLE = 'FluentWinUI3'
$probe = Join-Path $env:RUNNER_TEMP 'shrimply-qt-probe'
New-Item -ItemType Directory -Force $probe | Out-Null
Copy-Item crates/ui/components/components-qt/qml/DesktopWindow.qml $probe
@'
pragma Singleton
import QtQuick
QtObject { function text(value) { return value } }
'@ | Set-Content (Join-Path $probe 'ComponentTranslations.qml')
'singleton ComponentTranslations 1.0 ComponentTranslations.qml' | Set-Content (Join-Path $probe 'qmldir')
@'
import QtQuick
import QtQuick.Controls
import QtTest

TestCase {
    name: "ShrimplyChrome"
    when: windowShown
    DesktopWindow {
        id: launcher
        visible: true
        width: 760
        height: 560
        title: "Shrimply Chrome Probe"
        showHeader: true
        headerControls: [ ToolButton { text: "File" }, ToolButton { text: "View" } ]
    }
    DesktopWindow {
        id: settings
        visible: true
        width: 600
        height: 450
        title: "Shrimply Settings Probe"
        dialogWindow: true
        transientParent: launcher
    }
    function test_sharedChrome() {
        verify(launcher.windowsChrome && settings.windowsChrome)
        verify((launcher.flags & Qt.ExpandedClientAreaHint) !== 0)
        verify((launcher.flags & Qt.WindowTitleHint) === 0)
        verify((launcher.flags & Qt.WindowMaximizeButtonHint) !== 0)
        verify((settings.flags & Qt.WindowMaximizeButtonHint) === 0)
        verify(launcher.header.visible && settings.header.visible)
        verify(launcher.header.height >= 32 && launcher.header.height < 44)
        compare(launcher.contentItem.mapToItem(launcher.header, 0, 0).y, launcher.header.height)
        compare(settings.contentItem.mapToItem(settings.header, 0, 0).y, settings.header.height)
        verify(launcher.width - launcher.headerWidth >= 144)
        verify(settings.width - settings.headerWidth >= 48)
        launcher.extendContentIntoHeader = true
        tryCompare(launcher, "topPadding", 0)
        compare(launcher.contentItem.mapToItem(launcher.header, 0, 0).y, 0)
        compare(settings.contentItem.mapToItem(settings.header, 0, 0).y, settings.header.height)
        launcher.extendContentIntoHeader = false
        tryCompare(launcher, "topPadding", launcher.header.height)
    }
}
'@ | Set-Content (Join-Path $probe 'tst_chrome.qml')
$runner = Join-Path $env:QT_ROOT_DIR 'bin/qmltestrunner.exe'
$log = Join-Path $probe 'qml-results.txt'
$test = Join-Path $probe 'tst_chrome.qml'
$process = Start-Process $runner -ArgumentList @('-input', "`"$test`"", '-o', "`"$log,txt`"") -Wait -PassThru
if (Test-Path $log) { Get-Content $log } else { throw 'QtTest did not create its result log' }
exit $process.ExitCode
