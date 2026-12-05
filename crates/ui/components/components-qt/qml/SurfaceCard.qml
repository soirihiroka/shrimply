import QtQuick

Rectangle {
    property bool emphasized: false
    readonly property bool highContrast: Application.styleHints.accessibility.contrastPreference === Qt.HighContrast

    SystemPalette { id: palette }

    radius: 6
    color: highContrast ? palette.window : Qt.tint(palette.window, Qt.rgba(
        palette.windowText.r, palette.windowText.g, palette.windowText.b, emphasized ? 0.10 : 0.045))
    border.color: highContrast ? palette.windowText : Qt.tint(palette.window, Qt.rgba(
        palette.windowText.r, palette.windowText.g, palette.windowText.b, 0.13))
    border.width: 1
}
