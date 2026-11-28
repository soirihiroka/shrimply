import QtQuick
import QtQuick.Controls

Menu {
    id: root
    required property var editor
    property var typoBackend: null
    property int typoIndex: -1
    readonly property int correctionCount: typoBackend === null
        ? 0 : typoBackend.typoCorrectionCount(typoIndex)
    popupType: Popup.Window

    function openAt(x, y, typo) {
        typoIndex = typo
        popup(editor, x, y)
    }

    onClosed: typoIndex = -1

    Instantiator {
        model: root.correctionCount
        delegate: MenuItem {
            required property int index
            text: root.typoBackend.typoCorrection(root.typoIndex, index)
            onTriggered: {
                root.editor.text = root.typoBackend.applyCorrection(root.typoIndex, index)
                root.editor.forceActiveFocus(Qt.PopupFocusReason)
            }
        }
        onObjectAdded: function(index, object) { root.insertItem(index, object) }
        onObjectRemoved: function(index, object) { root.removeItem(object) }
    }

    Instantiator {
        model: root.correctionCount > 0 ? 1 : 0
        delegate: MenuSeparator {}
        onObjectAdded: function(index, object) { root.insertItem(root.correctionCount, object) }
        onObjectRemoved: function(index, object) { root.removeItem(object) }
    }

    MenuItem {
        text: ComponentTranslations.text("Undo")
        enabled: !root.editor.readOnly && root.editor.canUndo
        onTriggered: root.editor.undo()
    }
    MenuItem {
        text: ComponentTranslations.text("Redo")
        enabled: !root.editor.readOnly && root.editor.canRedo
        onTriggered: root.editor.redo()
    }
    MenuSeparator {}
    MenuItem {
        text: ComponentTranslations.text("Cut")
        enabled: !root.editor.readOnly && root.editor.selectedText.length > 0
        onTriggered: root.editor.cut()
    }
    MenuItem {
        text: ComponentTranslations.text("Copy")
        enabled: root.editor.selectedText.length > 0
        onTriggered: root.editor.copy()
    }
    MenuItem {
        text: ComponentTranslations.text("Paste")
        enabled: !root.editor.readOnly && root.editor.canPaste
        onTriggered: root.editor.paste()
    }
    MenuItem {
        text: ComponentTranslations.text("Delete")
        enabled: !root.editor.readOnly && root.editor.selectedText.length > 0
        onTriggered: root.editor.remove(root.editor.selectionStart, root.editor.selectionEnd)
    }
    MenuSeparator {}
    MenuItem {
        text: ComponentTranslations.text("Select All")
        enabled: root.editor.length > 0
        onTriggered: root.editor.selectAll()
    }
}
