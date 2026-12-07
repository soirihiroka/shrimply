import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl

Item {
    id: indicator

    required property url iconSource
    required property color iconColor
    property bool busy: false

    implicitWidth: 16
    implicitHeight: 16

    ColorImage {
        anchors.centerIn: parent
        width: indicator.implicitWidth
        height: indicator.implicitHeight
        visible: !indicator.busy
        source: indicator.iconSource
        color: indicator.iconColor
        sourceSize.width: width
        sourceSize.height: height
    }

    BusyIndicator {
        anchors.centerIn: parent
        width: indicator.implicitWidth
        height: indicator.implicitHeight
        padding: 0
        clip: true
        palette.accent: indicator.iconColor
        palette.text: indicator.iconColor
        palette.dark: indicator.iconColor
        visible: running
        running: indicator.busy
    }
}
