import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import dev.shrimply.components.native 1.0

ColumnLayout {
    id: root
    property string value: ""
    property alias output: result.text
    property string error: ""
    property var diagnosticProvider: null
    property var names: []
    property string copilotKind: ""
    property int diagnosticDebounce: 250
    signal edited(string value)
    signal committed(string value)
    spacing: 6

    function updateDiagnostic(source) {
        const diagnostic = diagnosticProvider ? diagnosticProvider(source) : []
        message.text = diagnostic.length > 0 ? diagnostic[0] : ""
    }

    component ExpressionSurface: CodeEditorItem {
        ToolTip.delay: 420
        ToolTip.text: hoverText
        ToolTip.visible: ToolTip.text.length > 0
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.preferredHeight: 86
        spacing: 6
        ExpressionSurface {
            id: editor
            Layout.fillWidth: true
            Layout.fillHeight: true
            source: root.value
            names: root.names
            copilotKind: root.copilotKind
            dark: message.palette.base.hslLightness < 0.5
            Accessible.role: Accessible.EditableText
            Accessible.name: ComponentTranslations.text("Expression")
            onEdited: function(source) { root.edited(source); diagnosticTimer.restart() }
            onCommitted: root.committed(source)
        }
        Button {
            Layout.alignment: Qt.AlignTop
            display: AbstractButton.IconOnly
            icon.source: "qrc:/shrimply/icons/view-fullscreen-symbolic.svg"
            text: ComponentTranslations.text("Open larger editor")
            onClicked: largeEditor.open()
        }
    }
    Label {
        id: message
        Layout.fillWidth: true
        visible: text.length > 0
        color: palette.brightText
        wrapMode: Text.Wrap
    }
    ReadOnlyField {
        id: result
        Layout.fillWidth: true
        ToolTip.visible: hovered && root.error.length > 0
        ToolTip.text: root.error
    }
    Timer {
        id: diagnosticTimer
        interval: root.diagnosticDebounce
        onTriggered: root.updateDiagnostic(largeEditor.opened ? expandedEditor.source : editor.source)
    }
    Component.onCompleted: root.updateDiagnostic(editor.source)
    Component.onDestruction: editor.commit()

    Dialog {
        id: largeEditor
        title: ComponentTranslations.text("Expression")
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(720, Overlay.overlay.width - 24)
        height: Math.min(460, Overlay.overlay.height - 24)
        standardButtons: Dialog.Close
        contentItem: ExpressionSurface {
            id: expandedEditor
            names: root.names
            copilotKind: root.copilotKind
            dark: editor.dark
            Accessible.role: Accessible.EditableText
            Accessible.name: ComponentTranslations.text("Expression")
            onEdited: function(source) {
                editor.setSource(source)
                root.edited(source)
                diagnosticTimer.restart()
            }
            onCommitted: root.committed(source)
        }
        onClosed: expandedEditor.commit()
        onOpened: {
            expandedEditor.setSource(editor.source)
            expandedEditor.forceActiveFocus()
        }
    }
}
