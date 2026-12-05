pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: root

    property bool dialogWindow: false
    property bool showHeader: false
    property bool immersive: false
    property alias headerControls: controls.data
    readonly property bool windowsChrome: Qt.platform.os === "windows" && !immersive
    readonly property real headerWidth: row.width

    flags: (dialogWindow ? Qt.Dialog : Qt.Window) | (windowsChrome
        ? Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint | Qt.CustomizeWindowHint
          | Qt.WindowSystemMenuHint | Qt.WindowCloseButtonHint
          | (dialogWindow ? 0 : Qt.WindowMinimizeButtonHint | Qt.WindowMaximizeButtonHint)
        : immersive ? Qt.FramelessWindowHint : 0)

    header: Rectangle {
        id: bar

        // Qt 6.11 reports unscaled Windows caption margins on high-DPI displays.
        // Its caption buttons are 1.5 caption heights wide.
        readonly property real captionHeight: root.windowsChrome ? Math.max(32, SafeArea.margins.top) : 0
        readonly property real captionWidth: Math.ceil(captionHeight * 1.5) * (root.dialogWindow ? 1 : 3)

        visible: !root.immersive && (root.windowsChrome || root.showHeader)
        implicitHeight: Math.max(captionHeight, row.implicitHeight + 4)
        color: root.palette.window

        RowLayout {
            id: row
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: bar.captionWidth + 8
            spacing: 12

            RowLayout {
                id: controls
                visible: root.showHeader
                spacing: 4
            }

            Label {
                visible: root.windowsChrome
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                elide: Text.ElideRight
                text: root.title
                textFormat: Text.PlainText
            }

            Item {
                visible: !root.windowsChrome
                Layout.fillWidth: true
            }
        }
    }
}
