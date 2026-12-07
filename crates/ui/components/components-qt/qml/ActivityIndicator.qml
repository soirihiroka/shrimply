import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl

Item {
    id: indicator

    required property url iconSource
    required property color iconColor
    property bool busy: false
    property bool rotateIcon: false

    implicitWidth: 16
    implicitHeight: 16

    Item {
        anchors.centerIn: parent
        width: indicator.implicitWidth
        height: indicator.implicitHeight
        clip: true

        ColorImage {
            id: glyph
            anchors.fill: parent
            visible: !indicator.busy || indicator.rotateIcon
            source: indicator.iconSource
            color: indicator.iconColor
            sourceSize.width: indicator.implicitWidth
            sourceSize.height: indicator.implicitHeight

            NumberAnimation on rotation {
                running: indicator.busy && indicator.rotateIcon
                from: 0
                to: 360
                duration: 1000
                loops: Animation.Infinite
                onStopped: glyph.rotation = 0
            }
        }

        BusyIndicator {
            anchors.fill: parent
            padding: 0
            visible: running
            running: indicator.busy && !indicator.rotateIcon
        }
    }
}
