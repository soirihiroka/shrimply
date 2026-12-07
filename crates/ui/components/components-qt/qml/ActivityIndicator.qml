import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl

Item {
    id: indicator

    property url iconSource
    required property color foreground
    property bool busy: false

    implicitWidth: 16
    implicitHeight: 16

    ColorImage {
        anchors.centerIn: parent
        width: indicator.implicitWidth
        height: indicator.implicitHeight
        visible: !indicator.busy
        source: indicator.iconSource
        color: indicator.foreground
        sourceSize.width: width
        sourceSize.height: height
    }

    BusyIndicator {
        anchors.centerIn: parent
        width: indicator.implicitWidth
        height: indicator.implicitHeight
        padding: 0
        clip: true
        palette.accent: indicator.foreground
        palette.text: indicator.foreground
        palette.dark: indicator.foreground
        visible: running
        running: indicator.busy
    }
}
