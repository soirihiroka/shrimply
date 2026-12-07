pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: root

    property bool dialogWindow: false
    property bool showHeader: false
    property bool extendContentIntoHeader: false
    property bool immersive: false
    property alias headerControls: controls.data
    property Component headerTitle
    readonly property bool windowsChrome: Qt.platform.os === "windows" && !immersive
    readonly property bool clientChrome: Qt.platform.os === "linux" && !immersive
    readonly property bool integratedChrome: windowsChrome || clientChrome
    readonly property real headerWidth: row.width - (clientChrome ? captionButtons.width : 0)

    flags: (dialogWindow ? Qt.Dialog : Qt.Window) | (windowsChrome
        ? Qt.ExpandedClientAreaHint | Qt.NoTitleBarBackgroundHint | Qt.CustomizeWindowHint
          | Qt.WindowSystemMenuHint | Qt.WindowCloseButtonHint
          | (dialogWindow ? 0 : Qt.WindowMinimizeButtonHint | Qt.WindowMaximizeButtonHint)
        : clientChrome || immersive ? Qt.FramelessWindowHint : 0)

    Binding on topPadding {
        when: root.extendContentIntoHeader && root.integratedChrome
        value: 0
    }

    function toggleMaximized() {
        if (visibility === Window.Maximized)
            showNormal()
        else
            showMaximized()
    }

    header: Rectangle {
        id: bar

        // Qt 6.11 reports unscaled Windows caption margins on high-DPI displays.
        // Its caption buttons are 1.5 caption heights wide.
        readonly property real captionHeight: root.windowsChrome ? Math.max(32, SafeArea.margins.top) : 0
        readonly property real captionWidth: Math.ceil(captionHeight * 1.5) * (root.dialogWindow ? 1 : 3)

        visible: !root.immersive && (root.integratedChrome || root.showHeader)
        implicitHeight: Math.max(captionHeight, row.implicitHeight + 4)
        color: root.extendContentIntoHeader ? "transparent" : root.palette.window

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

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumWidth: 0
                implicitHeight: titleLabel.implicitHeight

                Label {
                    id: titleLabel
                    anchors.fill: parent
                    visible: !root.headerTitle && root.integratedChrome && !root.extendContentIntoHeader
                    verticalAlignment: Text.AlignVCenter
                    elide: Text.ElideRight
                    text: root.title
                    textFormat: Text.PlainText
                }
                Loader {
                    anchors.fill: parent
                    active: root.showHeader && root.headerTitle !== null
                    sourceComponent: root.headerTitle
                }
                DragHandler {
                    enabled: root.clientChrome
                    target: null
                    onActiveChanged: if (active) root.startSystemMove()
                }
                TapHandler {
                    enabled: root.clientChrome && !root.dialogWindow
                    gesturePolicy: TapHandler.DragThreshold
                    onDoubleTapped: root.toggleMaximized()
                }
            }

            RowLayout {
                id: captionButtons
                visible: root.clientChrome
                spacing: 0

                CaptionButton {
                    visible: !root.dialogWindow
                    iconName: "minimize"
                    text: ComponentTranslations.text("Minimize")
                    onClicked: root.showMinimized()
                }
                CaptionButton {
                    visible: !root.dialogWindow
                    iconName: root.visibility === Window.Maximized ? "restore" : "maximize"
                    text: ComponentTranslations.text(root.visibility === Window.Maximized ? "Restore" : "Maximize")
                    onClicked: root.toggleMaximized()
                }
                CaptionButton {
                    iconName: "close"
                    text: ComponentTranslations.text("Close")
                    onClicked: root.close()
                }
            }
        }
    }

    component CaptionButton: ToolButton {
        required property string iconName
        Layout.preferredWidth: 44
        display: AbstractButton.IconOnly
        icon.source: "qrc:/shrimply/icons/caption-" + iconName + ".svg"
        icon.width: 14
        icon.height: 14
        ToolTip.visible: hovered
        ToolTip.text: text
    }

    MouseArea {
        id: resizeHandle
        parent: bar.parent
        anchors.fill: parent
        z: 2
        enabled: root.clientChrome && root.visibility === Window.Windowed
        hoverEnabled: enabled
        readonly property int edgeWidth: 5
        readonly property int edges: edgesAt(mouseX, mouseY)

        function edgesAt(x, y) {
            const horizontal = x < edgeWidth ? Qt.LeftEdge : x >= width - edgeWidth ? Qt.RightEdge : 0
            const vertical = y < edgeWidth ? Qt.TopEdge : y >= height - edgeWidth ? Qt.BottomEdge : 0
            return horizontal | vertical
        }

        containmentMask: QtObject {
            function contains(point: point): bool {
                return resizeHandle.edgesAt(point.x, point.y) !== 0
            }
        }
        cursorShape: {
            switch (edges) {
            case Qt.TopEdge: case Qt.BottomEdge: return Qt.SizeVerCursor
            case Qt.LeftEdge: case Qt.RightEdge: return Qt.SizeHorCursor
            case Qt.TopEdge | Qt.LeftEdge: case Qt.BottomEdge | Qt.RightEdge: return Qt.SizeFDiagCursor
            case Qt.TopEdge | Qt.RightEdge: case Qt.BottomEdge | Qt.LeftEdge: return Qt.SizeBDiagCursor
            default: return Qt.ArrowCursor
            }
        }
        onPressed: mouse => root.startSystemResize(edgesAt(mouse.x, mouse.y))
    }
}
