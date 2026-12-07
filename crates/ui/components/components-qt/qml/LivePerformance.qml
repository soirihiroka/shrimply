pragma ComponentBehavior: Bound

import QtQuick
import dev.shrimply.components
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: root

    LivePerformanceBackend { id: backend }
    Timer {
        interval: backend.refreshInterval()
        repeat: true
        running: root.visible
        triggeredOnStart: true
        onTriggered: backend.refresh()
    }
    TextArea {
        id: clipboard
        visible: false
    }

    RowLayout {
        Layout.fillWidth: true
        Label {
            text: ComponentTranslations.text("Live Performance")
            font.bold: true
            Layout.fillWidth: true
        }
        ToolButton {
            icon.source: "qrc:/shrimply/icons/edit-clear-symbolic.svg"
            icon.color: palette.buttonText
            display: AbstractButton.IconOnly
            ToolTip.visible: hovered
            ToolTip.text: ComponentTranslations.text("Clear")
            onClicked: {
                backend.clear()
                backend.refresh()
            }
        }
        ToolButton {
            icon.source: "qrc:/shrimply/icons/edit-copy-symbolic.svg"
            icon.color: palette.buttonText
            display: AbstractButton.IconOnly
            ToolTip.visible: hovered
            ToolTip.text: ComponentTranslations.text("Copy JSON")
            onClicked: {
                clipboard.text = backend.reportJson()
                clipboard.selectAll()
                clipboard.copy()
                clipboard.deselect()
            }
        }
    }

    Repeater {
        model: backend.titles.length
        delegate: ColumnLayout {
            required property int index
            Layout.fillWidth: true
            Layout.topMargin: 6
            Layout.bottomMargin: 6
            spacing: 2
            Label {
                text: backend.titles[index]
                Layout.fillWidth: true
            }
            Label {
                text: backend.subtitles[index]
                color: palette.placeholderText
                font.pixelSize: Math.max(10, Application.font.pixelSize - 2)
                wrapMode: Text.Wrap
                Layout.fillWidth: true
            }
            Rectangle {
                Layout.fillWidth: true
                height: 1
                color: palette.mid
            }
        }
    }
}
