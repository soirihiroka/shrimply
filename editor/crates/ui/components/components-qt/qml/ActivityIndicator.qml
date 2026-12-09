import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl

Item {
    id: indicator

    property url iconSource
    required property color foreground
    property bool busy: false
    property int iconSize: 16
    property int spinnerSize: 16

    implicitWidth: Math.max(iconSize, spinnerSize)
    implicitHeight: implicitWidth

    ColorImage {
        anchors.centerIn: parent
        width: indicator.iconSize
        height: indicator.iconSize
        visible: !indicator.busy
        source: indicator.iconSource
        color: indicator.foreground
        sourceSize.width: width
        sourceSize.height: height
    }

    BusyIndicator {
        anchors.centerIn: parent
        width: indicator.spinnerSize
        height: indicator.spinnerSize
        padding: 0
        clip: true
        palette.accent: indicator.foreground
        palette.text: indicator.foreground
        palette.dark: indicator.foreground
        visible: running
        running: indicator.busy
    }
}
