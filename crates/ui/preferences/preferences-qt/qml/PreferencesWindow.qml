pragma ComponentBehavior: Bound

import dev.shrimply.components
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import QtQml.Models

DesktopWindow {
    id: root

    required property var backend
    required property var owner
    property var documentProvider: () => backend.settingsDocument()
    property var commandHandler: command => backend.applySettings(command)
    property var chordRecorder
    property Component customPage
    property bool searching: false
    readonly property string categoryQuery: categorySearch.text
    readonly property var results: document.search_results
    readonly property bool showingResults: searching && Array.isArray(results)
    signal settingsClosed()
    property string serialized: ""
    property var document: ({})
    property int selected: 0
    property bool finishWhenIdle: false
    readonly property var copilot: document.copilot_login || ({})
    property string copilotNoticeId: ""
    readonly property var pages: document.controls || []
    readonly property var page: pages[selected]
    readonly property bool wide: width >= (document.wide_width || 780)

    title: document.title || backend.translate("Settings")
    transientParent: owner
    modality: Qt.WindowModal
    dialogWindow: true
    width: 900
    height: 610
    minimumWidth: 460
    minimumHeight: 390

    onSelectedChanged: if (scroll.contentItem) scroll.contentItem.contentY = scroll.contentItem.originY

    function refresh() {
        const next = documentProvider()
        if (serialized !== next)
            update(next)
        if (visible && copilot.browser) {
            const command = Object.assign({}, copilot.browser_reply, {success: Qt.openUrlExternally(copilot.browser)})
            send(command)
        }
        if (finishWhenIdle && !document.pending) {
            finishWhenIdle = false
            settingsClosed()
        }
    }

    function update(next) {
        serialized = next
        document = JSON.parse(next)
        if (root.visible && document.async_dialog)
            notice.showMessage(document.async_dialog)
    }

    function openPreferences(pageId) {
        refresh()
        const index = pages.findIndex(page => page.id === pageId)
        if (index >= 0)
            selected = index
        finishWhenIdle = false
        show()
        raise()
        requestActivate()
    }

    function send(command, onError) {
        const next = commandHandler(JSON.stringify(command))
        const result = JSON.parse(next)
        if (result.error) {
            if (onError) {
                onError(result.error)
                return false
            }
            notice.showMessage({title: root.title, body: result.error})
            return false
        }
        update(next)
        if (result.dialog)
            notice.showMessage(result.dialog)
        if (result.source_picker) {
            const picker = result.source_picker.folder ? folder : file
            picker.settings = result.source_picker
            picker.title = result.source_picker.title
            picker.open()
        }
        if (result.show_in_files) {
            const url = backend.revealSettingsPath(result.show_in_files)
            if (url.toString().length)
                Qt.openUrlExternally(url)
        }
        return true
    }

    function editSearch() {
        searching = true
        categorySearch.forceActiveFocus()
    }

    function closeSearch() {
        if (categorySearch.text.length) {
            categorySearch.clear()
            send(Object.assign({}, document.search.command, {query: ""}))
        }
        searching = false
    }

    function openResult(result) {
        const index = pages.findIndex(page => page.id === result.category)
        if (index < 0)
            return
        selected = index
        if (!wide)
            closeSearch()
        if (!customPage && result.section !== undefined) {
            Qt.callLater(() => {
                const section = sections.itemAt(result.section)
                const target = result.row == null ? section : section?.rowAt(result.row) || section
                if (target) {
                    const flick = scroll.contentItem
                    const point = target.mapToItem(pageContent, 0, 0)
                    flick.contentY = flick.originY + Math.min(point.y, Math.max(0, flick.contentHeight - flick.height))
                }
            })
        }
    }

    function activateSetting(action) {
        if (action.editor?.shortcut) {
            recorder.settings = action.editor
            recorder.open()
        } else if (action.editor) {
            editor.settings = action.editor
            editor.open()
        } else if (action.choices) {
            notice.showMessage(action)
        } else {
            send(action.command)
        }
    }

    onClosing: {
        closeSearch()
        if (document.close_command)
            send(document.close_command)
        if (document.pending)
            finishWhenIdle = true
        else
            settingsClosed()
    }
    onCopilotChanged: {
        const id = copilot.notice ? JSON.stringify(copilot.notice.id) : ""
        if (visible && id && id !== copilotNoticeId) {
            copilotNoticeId = id
            notice.showMessage(copilot.notice)
        }
        if (!id)
            copilotNoticeId = ""
        if (copilot.code && !id && visible && !copilotLogin.opened)
            copilotLogin.open()
        else if (!copilot.code && copilotLogin.opened)
            copilotLogin.close()
    }
    Dialog {
        id: copilotLogin
        title: root.copilot.title || ""
        modal: true
        anchors.centerIn: Overlay.overlay
        standardButtons: Dialog.Cancel
        onRejected: {
            if (root.copilot.cancel)
                root.send(root.copilot.cancel)
        }
        onClosed: codeCopied.stop()
        contentItem: Item {
            implicitWidth: loginContent.implicitWidth
            implicitHeight: loginContent.implicitHeight

            ColumnLayout {
                id: loginContent
                anchors.fill: parent

                Label {
                    text: root.copilot.instruction || ""
                }
                TextField {
                    id: copilotCode
                    text: root.copilot.code || ""
                    readOnly: true
                    selectByMouse: true
                    horizontalAlignment: TextInput.AlignHCenter
                    Layout.fillWidth: true
                }
                Button {
                    text: root.copilot.copy_label || ""
                    Layout.alignment: Qt.AlignHCenter
                    onClicked: {
                        copilotCode.selectAll()
                        copilotCode.copy()
                        codeCopied.restart()
                    }
                }
                Button {
                    visible: !!root.copilot.browserLink
                    text: root.copilot.browser_label || ""
                    onClicked: Qt.openUrlExternally(root.copilot.browserLink)
                }
            }
            Label {
                visible: codeCopied.running
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                padding: 8
                text: root.copilot.copied_label || ""
                color: palette.highlightedText
                background: Rectangle {
                    color: palette.highlight
                    radius: 6
                }
            }
        }
        Timer {
            id: codeCopied
            interval: 2000
        }
    }
    Shortcut {
        sequence: StandardKey.Cancel
        enabled: !editor.visible && !recorder.visible && !notice.visible && !copilotLogin.visible
        onActivated: root.searching ? root.closeSearch() : root.close()
    }
    Shortcut {
        sequence: StandardKey.Find
        enabled: !!root.document.search && !editor.visible && !recorder.visible && !notice.visible && !copilotLogin.visible
        onActivated: root.editSearch()
    }
    Timer { interval: 400; repeat: true; running: (root.visible && !root.customPage) || root.finishWhenIdle; onTriggered: root.refresh() }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 8

            ToolButton {
                text: root.document.search?.placeholder || ""
                visible: !!text && !root.searching
                icon.source: "qrc:/shrimply/icons/system-search-symbolic.svg"
                display: AbstractButton.IconOnly
                ToolTip.visible: hovered
                ToolTip.text: text
                onClicked: root.editSearch()
            }
            TextField {
                id: categorySearch
                visible: root.searching
                Layout.preferredWidth: 220
                Layout.fillWidth: !root.wide
                placeholderText: root.document.search?.placeholder || ""
                Accessible.name: placeholderText
                onTextEdited: root.send(Object.assign({}, root.document.search.command, {query: text}))
                onAccepted: if (root.results?.length) root.openResult(root.results[0])
            }
            ToolButton {
                visible: root.searching
                text: root.backend.translate("Close")
                icon.source: "qrc:/shrimply/icons/window-close-symbolic.svg"
                display: AbstractButton.IconOnly
                onClicked: root.closeSearch()
            }
            Item { Layout.fillWidth: true; visible: root.wide || !root.searching }
            SettingsActionButton { settingsAction: root.document.header_action }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            ScrollView {
                visible: root.wide || root.showingResults
                Layout.fillHeight: true
                Layout.fillWidth: !root.wide
                Layout.preferredWidth: 212
                padding: 8
                clip: true
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                Column {
                    width: parent.width
                    Label {
                        visible: root.showingResults && root.results?.length === 0
                        width: parent.width
                        padding: 8
                        text: root.document.search?.empty || ""
                        wrapMode: Text.Wrap
                    }
                    Repeater {
                        model: root.showingResults ? root.results : root.pages
                        ItemDelegate {
                            required property var modelData
                            required property int index
                            width: parent.width
                            text: modelData.label
                            icon.source: "qrc:/shrimply/icons/" + modelData.icon + ".svg"
                            icon.color: modelData.color || palette.text
                            highlighted: !root.showingResults && root.selected === index
                            Accessible.description: modelData.context || ""
                            ToolTip.visible: !!modelData.context && hovered
                            ToolTip.text: modelData.context || ""
                            onClicked: {
                                if (root.showingResults)
                                    root.openResult(modelData)
                                else
                                    root.selected = index
                            }
                        }
                    }
                }
            }

            ColumnLayout {
                visible: !!root.customPage && (root.wide || !root.showingResults)
                Layout.fillWidth: true
                Layout.fillHeight: true
                AdaptiveComboBox {
                    visible: !root.wide
                    Layout.fillWidth: true
                    model: root.pages.map(page => page.label)
                    currentIndex: root.selected
                    onActivated: index => root.selected = index
                }
                Loader {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    active: root.visible && !!root.customPage
                    sourceComponent: root.customPage
                }
            }

            ScrollView {
                id: scroll
                visible: !root.customPage && (root.wide || !root.showingResults)
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                padding: 0
                contentWidth: availableWidth
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                Column {
                    id: pageContent
                    width: scroll.availableWidth
                    readonly property real innerWidth: width - leftPadding - rightPadding
                    padding: 20
                    spacing: 20

                    AdaptiveComboBox {
                        visible: !root.wide
                        width: pageContent.innerWidth
                        model: root.pages.map(page => page.label)
                        currentIndex: root.selected
                        onActivated: index => root.selected = index
                    }
                    Label {
                        visible: root.wide && text.length > 0
                        text: root.page?.label || ""
                        font.pixelSize: 20
                        font.weight: Font.DemiBold
                    }
                    Repeater {
                        id: sections
                        model: root.customPage ? [] : root.page?.controls || []
                        SettingsSection {
                            width: pageContent.innerWidth
                            suppressTitle: root.wide && modelData.label === root.page?.label
                        }
                    }
                }
            }
        }
    }

    component SettingsSection: ColumnLayout {
        id: section
        required property var modelData
        property bool suppressTitle: false
        function rowAt(index) { return rows.itemAt(index) }
        visible: !!modelData.header_action || (modelData.controls || []).length > 0
        spacing: 6

        RowLayout {
            id: heading
            readonly property var action: section.modelData.header_action
            Layout.fillWidth: true
            Layout.bottomMargin: 2
            visible: title.text.length > 0 || !!action
            Label {
                id: title
                Layout.fillWidth: true
                text: section.suppressTitle ? "" : section.modelData.label || ""
                font.weight: Font.DemiBold
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
            }
            SettingsActionButton {
                settingsAction: heading.action
            }
        }
        Control {
            Layout.fillWidth: true
            visible: rows.count > 0
            background: Rectangle {
                color: root.palette.base
                border.color: root.palette.mid
                radius: 8
            }
            contentItem: ColumnLayout {
                spacing: 0
                Repeater {
                    id: rows
                    model: section.modelData.controls || []
                    SettingRow {}
                }
            }
        }
    }

    component SettingsActionButton: Button {
        required property var settingsAction
        visible: !!settingsAction
        enabled: settingsAction?.enabled !== false
        text: settingsAction?.label || ""
        icon.source: settingsAction?.icon ? "qrc:/shrimply/icons/" + settingsAction.icon + ".svg" : ""
        display: settingsAction?.icon ? AbstractButton.IconOnly : AbstractButton.TextOnly
        ToolTip.visible: !!settingsAction?.icon && hovered
        ToolTip.text: text
        onClicked: root.activateSetting(settingsAction)
    }

    component SettingRow: Control {
        id: row
        required property var modelData
        required property int index
        readonly property string kind: modelData.widget
        Layout.fillWidth: true
        Layout.minimumHeight: 56
        leftPadding: 16
        rightPadding: 16
        topPadding: 10
        bottomPadding: 10
        enabled: modelData.enabled !== false
        background: Item {
            Rectangle {
                visible: row.index > 0
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: row.palette.mid
            }
        }

        contentItem: RowLayout {
            spacing: 12
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                visible: row.kind !== "settings_list"
                Label {
                    text: row.modelData.label
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAnywhere
                    Layout.fillWidth: true
                }
                Label {
                    visible: text.length > 0
                    text: row.modelData.subtitle || ""
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                    opacity: 0.7
                }
            }
            ColumnLayout {
                visible: row.kind === "settings_list"
                Layout.fillWidth: true
                Repeater {
                    model: row.modelData.rows || []
                    RowLayout {
                        id: entry
                        required property var modelData
                        readonly property string selection: modelData.select ? row.modelData.selection || "" : ""
                        readonly property bool selected: modelData.selected === true
                        Layout.fillWidth: true
                        RadioButton {
                            visible: entry.selection === "radio"
                            enabled: entry.modelData.enabled !== false
                            checked: entry.selected
                            Accessible.name: entry.modelData.label
                            onClicked: {
                                checked = Qt.binding(() => entry.selected)
                                if (!entry.selected)
                                    root.send(entry.modelData.select)
                            }
                        }
                        CheckBox {
                            visible: entry.selection === "checkbox"
                            enabled: entry.modelData.enabled !== false
                            checked: entry.selected
                            nextCheckState: () => checkState
                            Accessible.name: entry.modelData.label
                            onClicked: root.send(Object.assign({}, entry.modelData.select, {value: !entry.selected}))
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                Layout.fillWidth: true
                                text: entry.modelData.label
                                textFormat: Text.PlainText
                                wrapMode: Text.WrapAnywhere
                            }
                            Label {
                                Layout.fillWidth: true
                                visible: !!text
                                text: entry.modelData.subtitle || entry.modelData.suffix?.label || ""
                                textFormat: Text.PlainText
                                wrapMode: Text.WordWrap
                                opacity: 0.7
                            }
                        }
                        ToolButton {
                            id: overflow
                            text: row.modelData.actions_label
                            icon.source: "qrc:/shrimply/icons/view-more-symbolic.svg"
                            display: AbstractButton.IconOnly
                            onClicked: actions.open()
                            Menu {
                                id: actions
                                y: overflow.height
                                Instantiator {
                                    model: (entry.modelData.details.choices || [entry.modelData.details]).concat(entry.modelData.remove)
                                    delegate: MenuItem {
                                        required property var modelData
                                        text: modelData.label
                                        enabled: modelData.enabled !== false
                                        onTriggered: root.activateSetting(modelData)
                                    }
                                    onObjectAdded: (index, item) => actions.insertItem(index, item)
                                    onObjectRemoved: (index, item) => actions.removeItem(item)
                                }
                            }
                        }
                    }
                }
                Button {
                    Layout.fillWidth: true
                    text: row.modelData.add?.label || ""
                    icon.source: "qrc:/shrimply/icons/list-add-symbolic.svg"
                    onClicked: root.activateSetting(row.modelData.add)
                }
            }
            Switch {
                visible: row.kind === "toggle"
                checked: row.modelData.selected === true
                Accessible.name: row.modelData.label
                onToggled: root.send(Object.assign({}, row.modelData.command, {value: checked}))
            }
            AdaptiveComboBox {
                visible: row.kind === "choice"
                Layout.maximumWidth: row.availableWidth * 0.48
                model: (row.modelData.choices || []).map(choice => choice.label)
                currentIndex: row.modelData.selected_index ?? -1
                displayText: row.modelData.display || ""
                Accessible.name: row.modelData.label
                onActivated: index => root.send(row.modelData.choices[index].command)
            }
            Button {
                visible: row.kind === "editor" || row.kind === "font"
                Layout.maximumWidth: row.availableWidth * 0.48
                text: row.modelData.display || root.backend.translate("Choose…")
                onClicked: {
                    if (row.kind === "font") {
                        fontDialog.open()
                    } else {
                        root.activateSetting(row.modelData)
                    }
                }
            }
            Label {
                visible: row.kind === "text"
                text: row.modelData.display || ""
                textFormat: Text.PlainText
                wrapMode: Text.WrapAnywhere
                Layout.maximumWidth: row.availableWidth * 0.48
                opacity: 0.7
            }
            Repeater {
                model: row.modelData.actions || []
                SettingsActionButton {
                    required property var modelData
                    settingsAction: modelData
                }
            }
            BusyIndicator { visible: row.kind === "loading"; running: visible }
        }
    }

    Dialog {
        id: recorder
        property var settings: ({})
        property var recorded: ({})
        property string feedback: ""
        title: settings.title || ""
        modal: true
        anchors.centerIn: Overlay.overlay
        width: Math.min(root.width - 32, 460)
        focus: true
        onOpened: capture.forceActiveFocus()
        onClosed: {
            recorded = ({})
            feedback = ""
        }
        function submit(command) {
            if (root.send(command, error => recorder.feedback = error))
                close()
        }
        contentItem: FocusScope {
            id: capture
            implicitWidth: recording.width
            implicitHeight: recording.implicitHeight
            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_Escape || event.key === Qt.Key_Tab
                    || event.key === Qt.Key_Backtab || event.key === Qt.Key_Return
                    || event.key === Qt.Key_Enter)
                    return
                const chord = JSON.parse(root.chordRecorder(event.key, event.modifiers))
                if (chord.chord) {
                    recorder.recorded = chord
                    recorder.feedback = ""
                }
                event.accepted = true
            }
            ColumnLayout {
                id: recording
                width: parent.width
                Label {
                    Layout.fillWidth: true
                    text: recorder.settings.instruction || ""
                    wrapMode: Text.WordWrap
                }
                Label {
                    visible: text.length > 0
                    text: recorder.recorded.label || ""
                    font.bold: true
                }
                Label {
                    Layout.fillWidth: true
                    visible: text.length > 0
                    text: recorder.feedback
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                }
                RowLayout {
                    Button {
                        text: recorder.settings.clear?.label || ""
                        enabled: recorder.settings.clear?.enabled === true
                        onClicked: recorder.submit(recorder.settings.clear.command)
                    }
                    Button {
                        text: recorder.settings.reset?.label || ""
                        enabled: recorder.settings.reset?.enabled === true
                        onClicked: recorder.submit(recorder.settings.reset.command)
                    }
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: recorder.settings.cancel_label || ""
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: recorder.settings.confirm_label || ""
                enabled: !!recorder.recorded.chord
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: recorder.submit(Object.assign({}, recorder.settings.command, {chord: recorder.recorded.chord}))
            }
        }
    }

    Dialog {
        id: serverConfig
        readonly property var configuration: root.document.server_config
        title: configuration?.title || ""
        modal: true
        anchors.centerIn: parent
        width: Math.min(root.width - 32, 560)
        height: Math.min(root.height - 32, 580)

        contentItem: ScrollView {
            id: configScroll
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            Column {
                width: configScroll.availableWidth
                spacing: 16
                Repeater {
                    model: serverConfig.configuration?.controls || []
                    SettingsSection { width: configScroll.availableWidth }
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: serverConfig.configuration?.close_label || ""
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
        }
        onClosed: if (configuration)
            root.send(configuration.close_command)
        onConfigurationChanged: {
            if (configuration && !visible)
                open()
            else if (!configuration && visible)
                close()
        }
    }

    Dialog {
        id: editor
        property var settings: ({})
        property bool submitting: false
        property string signInError: ""
        readonly property bool projectSignIn: settings.command?.action === "project_server_sign_in"
        readonly property var discovery: settings.discovery ? root.document.project_server_discovery : null
        modal: true
        closePolicy: submitting ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside
        anchors.centerIn: parent
        width: Math.min(root.width - 32, 420)
        title: settings.title || ""
        contentItem: ColumnLayout {
            Label {
                Layout.fillWidth: true
                visible: !!editor.discovery?.message
                text: editor.discovery?.message || ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
            }
            ComboBox {
                Layout.fillWidth: true
                enabled: !editor.submitting
                visible: model.length > 0
                model: (editor.discovery?.servers || []).map(server => server.label)
                currentIndex: -1
                displayText: editor.discovery?.label || ""
                Accessible.name: displayText
                onActivated: index => inputs.itemAt(0).text = editor.discovery.servers[index].url
            }
            Repeater {
                id: inputs
                model: editor.settings.fields || []
                TextField {
                    required property var modelData
                    Layout.fillWidth: true
                    enabled: !editor.submitting
                    placeholderText: modelData.label || ""
                    text: modelData.value || ""
                    echoMode: modelData.keyboard === "password" ? TextInput.Password : TextInput.Normal
                    Accessible.name: modelData.label || editor.title
                }
            }
            BusyIndicator { visible: editor.submitting; running: visible }
            Label {
                visible: text.length > 0
                Layout.fillWidth: true
                text: editor.signInError
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
            }
        }
        footer: DialogButtonBox {
            Button {
                text: editor.settings.cancel_label || ""
                enabled: !editor.submitting
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: editor.settings.confirm_label || ""
                enabled: !editor.submitting
                DialogButtonBox.buttonRole: editor.projectSignIn ? DialogButtonBox.ActionRole : DialogButtonBox.AcceptRole
                onClicked: if (editor.projectSignIn) editor.submit()
            }
        }
        function submit() {
            const values = []
            for (let index = 0; index < inputs.count; ++index)
                values.push(inputs.itemAt(index).text)
            const command = Object.assign({}, settings.command, {values: values})
            if (projectSignIn) {
                submitting = true
                signInError = ""
                root.send(command, error => {
                    submitting = false
                    signInError = error
                })
            } else {
                root.send(command)
            }
        }
        Connections {
            target: root
            function onDocumentChanged() {
                const status = root.document.project_server_sign_in
                if (!editor.submitting || !status || status.pending)
                    return
                editor.submitting = false
                if (status.error)
                    editor.signInError = status.error
                else
                    editor.accept()
            }
        }
        onOpened: if (settings.discovery) root.send(settings.discovery)
        onAccepted: if (!projectSignIn) submit()
        onClosed: {
            settings = ({})
            submitting = false
            signInError = ""
        }
    }

    Dialog {
        id: notice
        property var message: ({})
        function showMessage(model) {
            message = model
            open()
        }
        anchors.centerIn: parent
        width: Math.min(root.width - 32, 440)
        title: message.title || ""
        modal: true
        standardButtons: message.choices ? Dialog.Cancel : Dialog.Close
        contentItem: ColumnLayout {
            ScrollView {
                Layout.fillWidth: true
                Layout.maximumHeight: Math.max(120, root.height - 200)
                clip: true
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                Label {
                    width: parent.width
                    text: notice.message.body || ""
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
            }
            Repeater {
                model: notice.message.choices || []
                Button {
                    required property var modelData
                    Layout.fillWidth: true
                    text: modelData.label
                    onClicked: {
                        const action = modelData
                        notice.message = ({})
                        notice.close()
                        root.activateSetting(action)
                    }
                }
            }
        }
        onClosed: if (message.command) root.send(message.command)
    }
    FileDialog {
        id: file
        property var settings
        onAccepted: root.send(Object.assign({}, settings.complete, {path: root.backend.settingsPath(selectedFile)}))
        onRejected: root.send(settings.cancel)
    }
    FolderDialog {
        id: folder
        property var settings
        onAccepted: root.send(Object.assign({}, settings.complete, {path: root.backend.settingsPath(selectedFolder)}))
        onRejected: root.send(settings.cancel)
    }
    FontDialog {
        id: fontDialog
        onAccepted: root.send({action: "font_select_native", family: {local: {name: selectedFont.family}}})
    }
}
