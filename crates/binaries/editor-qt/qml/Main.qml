import QtCore
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Dialogs
import QtQuick.Effects
import QtQuick.Layouts
import QtQml.Models
import Qt.labs.qmlmodels
import dev.shrimply.components
import dev.shrimply.editor
import dev.shrimply.export
import dev.shrimply.inspector
import dev.shrimply.preferences

DesktopWindow {
    id: window

    width: 1800
    height: 1100
    minimumWidth: Math.max(backend.previewMinimumWidth(), integratedChrome ? 420 : 0)
    minimumHeight: 640
    visible: true
    title: backend.projectTitle
    showHeader: backend.ready
    immersive: fullscreenPreview
    palette.inactive.windowText: palette.active.windowText
    palette.inactive.buttonText: palette.active.buttonText
    palette.inactive.text: palette.active.text
    readonly property bool inspectorVisible: backend.inspectorVisible
    readonly property bool timelineVisible: backend.timelineVisible
    property bool fullscreenPreview: false
    property bool scopesVisible: false
    property bool rgbParade: false
    property int visibilityBeforeFullscreen: Window.Windowed
    property string destinationTitle
    property string destinationName

    function setPreviewFullscreen(fullscreen) {
        if (fullscreen === fullscreenPreview)
            return
        if (fullscreen) {
            visibilityBeforeFullscreen = visibility === Window.FullScreen ? Window.Windowed : visibility
            fullscreenPreview = true
            visibility = Window.FullScreen
        } else {
            fullscreenPreview = false
            visibility = visibilityBeforeFullscreen
        }
    }

    onVisibilityChanged: {
        if (fullscreenPreview && visibility !== Window.FullScreen)
            fullscreenPreview = false
    }

    EditorBackend {
        id: backend
    }

    property bool startupPending: true
    onFrameSwapped: {
        if (startupPending) {
            startupPending = false
            Qt.callLater(backend.begin)
        }
    }

    Timer {
        interval: 16
        repeat: true
        running: true
        onTriggered: backend.poll()
    }

    Connections {
        target: backend

        function onRequestTrust(explanation, details, files, folders) {
            trustDialog.explanation = explanation
            trustDialog.details = details
            trustDialog.fileCount = files
            trustDialog.folderCount = folders
            trustDialog.open()
        }
        function onRequestKdenlive() { kdenliveDialog.open() }
        function onRequestOtio() { otioDialog.open() }
        function onRequestRepair() { repairDialog.open() }
        function onRequestVersion(body, matchLabel, canOpenAnyway) {
            versionDialog.body = body
            versionDialog.matchLabel = matchLabel
            versionDialog.canOpenAnyway = canOpenAnyway
            versionDialog.open()
        }
        function onRequestDestination(title, suggestedName) {
            window.destinationTitle = title
            window.destinationName = suggestedName
            Qt.callLater(function() {
                const path = StandardPaths.writableLocation(StandardPaths.DocumentsLocation) + "/" + window.destinationName
                const selected = backend.showFileSaveDialog(
                    path,
                    window.destinationTitle,
                    backend.translate("Shrimply projects (*.shrimp)"),
                    "shrimp")
                backend.chooseDestination(selected.toString().length > 0, selected)
            })
        }
        function onRequestWarnings(body) {
            warningDialog.text = body
            warningDialog.open()
        }
        function onShowError(heading, body) {
            errorDialog.title = heading
            errorDialog.text = body
            errorDialog.open()
        }
        function onShowPlaybackError(body) {
            audioErrorDialog.text = body
            audioErrorDialog.open()
        }
        function onCanceled(exitCode) { Qt.exit(exitCode) }
    }

    Dialog {
        id: trustDialog
        property string explanation
        property string details
        property int fileCount
        property int folderCount
        title: ComponentTranslations.text("Trust %1 executable files?").arg(fileCount)
        modal: true
        anchors.centerIn: parent
        width: Math.min(640, window.width - 40)
        closePolicy: Popup.NoAutoClose
        contentItem: ColumnLayout {
            Label { text: trustDialog.explanation; wrapMode: Text.WordWrap; Layout.fillWidth: true }
            CheckBox { id: trustDetails; text: ComponentTranslations.text("Show files and folders") }
            ScrollView {
                visible: trustDetails.checked
                Layout.fillWidth: true
                Layout.preferredHeight: 220
                TextArea { text: trustDialog.details; readOnly: true; wrapMode: Text.Wrap; textFormat: TextEdit.PlainText }
            }
        }
        footer: DialogButtonBox {
            Button { text: ComponentTranslations.text("Cancel"); DialogButtonBox.buttonRole: DialogButtonBox.RejectRole; onClicked: { trustDialog.close(); backend.confirmTrust(0) } }
            Button { text: ComponentTranslations.text("Trust %1 files").arg(trustDialog.fileCount); onClicked: { trustDialog.close(); backend.confirmTrust(1) } }
            Button { text: ComponentTranslations.text("Trust %1 folders").arg(trustDialog.folderCount); onClicked: { trustDialog.close(); backend.confirmTrust(2) } }
        }
    }

    headerTitle: Component {
        Item {
            id: titleControl
            property bool editing: false

            function finish(commit) {
                if (!editing) return
                const value = nameField.text
                editing = false
                if (commit) backend.renameProject(value)
            }

            Item {
                anchors.centerIn: parent
                width: Math.min(220, Math.max(0, parent.width - 72))
                height: parent.height

                ToolButton {
                    anchors.fill: parent
                    visible: !titleControl.editing
                    text: backend.projectName
                    Accessible.name: backend.translate("Rename project")
                    onClicked: {
                        nameField.text = backend.projectName
                        titleControl.editing = true
                        nameField.forceActiveFocus()
                        nameField.selectAll()
                    }
                }
                TextField {
                    id: nameField
                    anchors.fill: parent
                    visible: titleControl.editing
                    horizontalAlignment: Text.AlignHCenter
                    onAccepted: titleControl.finish(true)
                    onActiveFocusChanged: if (!activeFocus) titleControl.finish(true)
                    Keys.onEscapePressed: titleControl.finish(false)
                }
                BusyIndicator {
                    anchors.right: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    width: 28
                    height: 28
                    visible: backend.projectSaving
                    running: visible
                    Accessible.name: backend.translate("Saving")
                }
                ToolButton {
                    anchors.right: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    visible: backend.projectSaveError.length > 0
                    icon.source: "qrc:/shrimply/icons/dialog-error-symbolic.svg"
                    display: AbstractButton.IconOnly
                    text: backend.translate("Save failed")
                    onClicked: saveError.open()
                }
                Dialog {
                    id: saveError
                    title: backend.translate("Save failed")
                    standardButtons: Dialog.Close
                    parent: Overlay.overlay
                    anchors.centerIn: parent
                    Label { text: backend.projectSaveError; wrapMode: Text.Wrap; width: 360 }
                }
                ToolButton {
                    anchors.left: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    icon.source: "qrc:/shrimply/icons/sliders-symbolic.svg"
                    display: AbstractButton.IconOnly
                    text: backend.translate("Project Settings")
                    ToolTip.visible: hovered
                    ToolTip.text: text
                    onClicked: {
                        projectSettingsWindow.show()
                        projectSettingsWindow.raise()
                        projectSettingsWindow.requestActivate()
                    }
                }
            }
        }
    }

    DesktopWindow {
        id: projectSettingsWindow
        title: backend.translate("Project Settings")
        width: 480
        height: 560
        minimumWidth: 360
        minimumHeight: 360
        transientParent: window
        dialogWindow: true
        modality: Qt.WindowModal
        Dialog {
            id: projectSettingsError
            anchors.centerIn: parent
            title: backend.translate("Project Settings")
            modal: true
            standardButtons: Dialog.Ok
            contentItem: Label {
                text: projectSettingsError.message
                wrapMode: Text.WordWrap
            }
            property string message
        }
        ColumnLayout {
            anchors.fill: parent
            Item {
                id: projectCategories
                Layout.alignment: Qt.AlignHCenter
                implicitWidth: childrenRect.width
                implicitHeight: childrenRect.height
            }
            Loader {
                Layout.fillWidth: true
                Layout.fillHeight: true
                active: projectSettingsWindow.visible
                sourceComponent: InspectorView {
                    projectDialog: true
                    categoryBarParent: projectCategories
                    onError: function(body) {
                        projectSettingsError.message = body
                        projectSettingsError.open()
                    }
                }
            }
        }
    }

    component PaneButton: ToolButton {
        display: AbstractButton.IconOnly
        ToolTip.visible: hovered
        ToolTip.text: text
    }

    Action {
        id: inspectorAction
        text: backend.translate("Toggle Inspector")
        icon.source: "qrc:/shrimply/icons/sidebar-show-symbolic.svg"
        checkable: true
        checked: window.inspectorVisible
        onTriggered: backend.toggleInspector()
    }
    Action {
        id: timelineAction
        text: backend.translate("Toggle Timeline")
        icon.source: "qrc:/shrimply/icons/panel-bottom-symbolic.svg"
        checkable: true
        checked: window.timelineVisible
        onTriggered: backend.toggleTimeline()
    }
    Action {
        id: scopesAction
        text: backend.translate("Toggle Scopes")
        icon.source: "qrc:/shrimply/icons/sidebar-show-right-symbolic.svg"
        checkable: true
        checked: window.scopesVisible
        enabled: backend.ready
        onTriggered: window.scopesVisible = checked
    }

    headerControls: [
        PaneButton { action: inspectorAction },
        PaneButton { action: timelineAction },
        PaneButton { action: scopesAction },
        MenuBar {
            background: null
            topPadding: 0
            bottomPadding: 0
            leftPadding: 0
            rightPadding: 0
            delegate: MenuBarItem {
                id: menuItem
                MenuInput { id: menuInput }
                onPressed: if (menu) menu.bottomSheet = menu.usesBottomSheet(menuInput.takeTouch())
            }

            AdaptiveMenu {
                title: backend.translate("File")
                pointerPopupType: Popup.Native

                Action {
                    text: backend.translate("Export")
                    enabled: !exportWindow.busy
                    onTriggered: exportWindow.openExport()
                }
                MenuSeparator {}
                Action { text: backend.translate("Quit"); onTriggered: Qt.quit() }
            }

            AdaptiveMenu {
                title: backend.translate("View")
                pointerPopupType: Popup.Native
                MenuItem { action: inspectorAction; text: backend.translate("Inspector") }
                MenuItem { action: timelineAction; text: backend.translate("Timeline") }
                MenuItem { action: scopesAction; text: backend.translate("Scopes") }
                Action {
                    text: backend.translate("Fullscreen Preview")
                    checkable: true
                    Binding on checked { value: window.fullscreenPreview }
                    onTriggered: window.setPreviewFullscreen(!window.fullscreenPreview)
                }
            }
        },
        ToolButton {
            id: projectMenuButton
            display: AbstractButton.IconOnly
            property var document: JSON.parse(backend.projectMenu())
            text: document.label
            icon.source: "qrc:/shrimply/icons/" + document.icon + ".svg"
            MenuInput { id: projectMenuInput }
            onClicked: {
                projectMenuButton.document = JSON.parse(backend.projectMenu())
                projectOptions.presentForInput(projectMenuButton, projectMenuInput.takeTouch())
            }
            ToolTip.visible: hovered
            ToolTip.text: text
        },
        RowLayout {
            id: inspectorCategories
            visible: window.inspectorVisible
        }
    ]

    property var shortcutCommands: []
    property var shortcutSequences: ({})
    readonly property string shortcutFocus: previewLoader.item?.activeFocus ? "preview"
        : timelineLoader.item?.activeFocus ? "timeline" : "editor"
    function refreshShortcuts() {
        if (!backend.ready)
            return
        const commands = JSON.parse(backend.shortcutBindings())
        if (!shortcutCommands.length)
            shortcutCommands = commands
        const sequences = ({})
        for (const command of commands)
            sequences[command.id] = command.sequences
        shortcutSequences = sequences
    }

    Repeater {
        model: window.shortcutCommands
        Item {
            id: binding
            required property var modelData
            Shortcut {
                sequences: window.shortcutSequences[binding.modelData.id] || []
                enabled: backend.ready && !shortcutsWindow.visible && !preferencesWindow.visible
                    && binding.modelData.focus.includes(window.shortcutFocus)
                autoRepeat: binding.modelData.scope === "playback"
                onActivated: {
                    const id = binding.modelData.id
                    if (binding.modelData.scope === "playback") {
                        backend.playbackShortcut(id)
                    } else {
                        switch (id) {
                        case "export": if (!exportWindow.busy) exportWindow.openExport(); break
                        case "toggle-inspector": backend.toggleInspector(); break
                        case "toggle-timeline": backend.toggleTimeline(); break
                        case "fullscreen-preview": window.setPreviewFullscreen(!window.fullscreenPreview); break
                        case "close": window.close(); break
                        case "quit": Qt.quit(); break
                        default: Qt.callLater(backend.activateProjectMenu, id)
                        }
                    }
                }
            }
        }
    }

    Connections {
        target: backend
        function onReadyChanged() { window.refreshShortcuts() }
        function onShortcutsChanged() { window.refreshShortcuts() }
        function onProjectShortcutsRequested() { shortcutsWindow.openPreferences() }
        function onProjectPreferencesRequested() { preferencesWindow.openPreferences() }
        function onProjectAboutRequested() { aboutWindow.openAbout() }
    }

    component ProjectMenu: AdaptiveMenu {
        id: menu
        required property var entries
        pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window
        Instantiator {
            model: menu.entries
            delegate: projectMenuDelegates
            onObjectAdded: (index, object) => {
                if (object instanceof Menu) menu.insertMenu(index, object)
                else menu.insertItem(index, object)
            }
            onObjectRemoved: (index, object) => {
                if (object instanceof Menu) menu.takeMenu(index)
                else menu.takeItem(index)
            }
        }
    }

    DelegateChooser {
        id: projectMenuDelegates
        role: "kind"
        DelegateChoice {
            roleValue: "action"
            delegate: MenuItem {
                required property var modelData
                text: modelData.label
                enabled: modelData.enabled
                onTriggered: Qt.callLater(backend.activateProjectMenu, modelData.action)
            }
        }
        DelegateChoice { roleValue: "separator"; delegate: MenuSeparator {} }
        DelegateChoice {
            roleValue: "submenu"
            delegate: ProjectMenu {
                required property var modelData
                title: modelData.label
                entries: modelData.entries
                bottomSheet: projectOptions.bottomSheet
            }
        }
    }

    ProjectMenu {
        id: projectOptions
        entries: projectMenuButton.document.entries
        pointerAnchor: projectMenuButton
        pointerOffsetY: projectMenuButton.height
    }

    AboutWindow {
        id: aboutWindow
        backend: backend
        owner: window
    }

    ExportWindow {
        id: exportWindow
        owner: window
    }

    PreferencesWindow {
        id: preferencesWindow
        backend: backend
        owner: window
    }

    PreferencesWindow {
        id: shortcutsWindow
        backend: backend
        owner: window
        documentProvider: () => backend.shortcutDocument()
        commandHandler: command => backend.applyShortcutSettings(command)
        chordRecorder: (key, modifiers) => backend.recordShortcut(key, modifiers)
    }

    Timer {
        interval: 150
        running: backend.ready
        repeat: true
        onTriggered: backend.pollCopilot()
    }

    Pane {
        id: projectLoading
        anchors.fill: parent
        visible: !backend.ready

        ColumnLayout {
            anchors.centerIn: parent
            spacing: 14

            AnimatedImage {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: 160
                Layout.preferredHeight: 180
                source: "qrc:/shrimply/loading-shrimp.gif"
                playing: projectLoading.visible
                smooth: false
            }
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: backend.translate("Loading project…")
                font.pointSize: 18
                font.bold: true
            }
            Label {
                Layout.alignment: Qt.AlignHCenter
                text: backend.translate(backend.loadingText)
                opacity: 0.7
            }
        }
    }

    component ThinSplitView: SplitView {
        id: split
        property real dividerExtent: 0
        handle: Rectangle {
            id: divider
            implicitWidth: 1
            implicitHeight: 1
            onWidthChanged: split.dividerExtent = split.orientation === Qt.Horizontal ? width : height
            onHeightChanged: split.dividerExtent = split.orientation === Qt.Horizontal ? width : height
            color: SplitHandle.pressed ? split.palette.highlight : split.palette.mid
            containmentMask: Item {
                readonly property bool vertical: split.orientation === Qt.Horizontal
                x: vertical ? (divider.width - width) / 2 : 0
                y: vertical ? 0 : (divider.height - height) / 2
                width: vertical ? Math.max(divider.width, Qt.styleHints.startDragDistance * 2) : divider.width
                height: vertical ? divider.height : Math.max(divider.height, Qt.styleHints.startDragDistance * 2)
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        visible: backend.ready
        spacing: 0

        ThinSplitView {
            id: verticalSplit
            Layout.fillWidth: true
            Layout.fillHeight: true
            orientation: Qt.Vertical
            property bool trackingDivider: false
            onResizingChanged: {
                if (resizing) {
                    trackingDivider = true
                } else if (trackingDivider) {
                    if (timelinePane.visible && height > 0)
                        backend.saveTimelineFraction(editorTop.height, timelinePane.height)
                    trackingDivider = false
                }
            }

            Item {
                id: editorTop
                SplitView.fillWidth: true
                SplitView.fillHeight: true
                SplitView.preferredHeight: 660
                readonly property real inspectorWidth: Math.max(backend.inspectorWidth, inspectorView.implicitWidth)
                readonly property bool inspectorOverlay: backend.inspectorOverlay(window.width)

                ThinSplitView {
                    id: horizontalSplit
                    anchors.fill: parent
                    orientation: Qt.Horizontal
                    property bool trackingDivider: false
                    onResizingChanged: {
                        if (resizing) {
                            trackingDivider = true
                        } else if (trackingDivider) {
                            if (inspectorSlot.visible)
                                backend.saveInspectorWidth(inspectorSlot.width)
                            trackingDivider = false
                        }
                    }

                    Item {
                        id: inspectorSlot
                        visible: window.inspectorVisible && !window.fullscreenPreview && !editorTop.inspectorOverlay
                        Binding {
                            target: inspectorSlot.SplitView
                            property: "preferredWidth"
                            restoreMode: Binding.RestoreNone
                            value: editorTop.inspectorWidth
                            when: !horizontalSplit.resizing && !horizontalSplit.trackingDivider
                        }
                        SplitView.minimumWidth: inspectorView.implicitWidth
                    }

                ColumnLayout {
                    SplitView.fillWidth: true
                    SplitView.fillHeight: true
                    SplitView.minimumWidth: backend.previewMinimumWidth()
                    spacing: 0

                    SplitView {
                        id: scopeSplit
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        readonly property bool stacked: backend.scopesStacked(width)
                        readonly property bool showing: window.scopesVisible && !window.fullscreenPreview && backend.ready
                        property real savedWidth: 0
                        property real savedHeight: 0
                        readonly property real total: stacked ? height : width
                        readonly property real openExtent: backend.scopesExtent(total, stacked, stacked ? savedHeight : savedWidth)
                        property real progress: showing ? 1 : 0
                        property bool trackingDivider: false
                        orientation: stacked ? Qt.Vertical : Qt.Horizontal

                        Behavior on progress {
                            NumberAnimation {
                                duration: backend.panelAnimationDuration()
                                easing.type: Easing.OutCubic
                            }
                        }
                        onResizingChanged: {
                            if (resizing) {
                                trackingDivider = progress === 1
                            } else if (trackingDivider) {
                                if (stacked) savedHeight = scopePane.height
                                else savedWidth = scopePane.width
                                trackingDivider = false
                            }
                        }

                        RowLayout {
                            SplitView.fillWidth: !scopeSplit.stacked
                            SplitView.fillHeight: scopeSplit.stacked
                            spacing: 0

                            ToolBar {
                                id: previewToolbar
                                readonly property var rail: JSON.parse(backend.previewRail())
                                visible: !window.fullscreenPreview && backend.previewControlsVisible

                                Layout.fillHeight: true
                                Layout.preferredWidth: rail.width
                                leftPadding: 0
                                rightPadding: 0
                                topPadding: rail.padding
                                bottomPadding: rail.padding

                                contentItem: Flickable {
                                    clip: true
                                    contentWidth: width
                                    contentHeight: previewToolColumn.height
                                    flickableDirection: Flickable.VerticalFlick
                                    boundsBehavior: Flickable.StopAtBounds

                                    Column {
                                        id: previewToolColumn

                                        anchors.top: parent.top
                                        anchors.left: parent.left
                                        anchors.right: parent.right
                                        spacing: previewToolbar.rail.spacing

                                        component PreviewRailShape: Rectangle {
                                            implicitWidth: previewToolbar.rail.slot_size
                                            implicitHeight: implicitWidth
                                            radius: previewToolbar.rail.radius
                                        }

                                        component PreviewRailText: Label {
                                            font.family: backend.fixedFontFamily
                                            horizontalAlignment: Text.AlignHCenter
                                            verticalAlignment: Text.AlignVCenter
                                        }

                                        component PreviewRailDivider: ToolSeparator {
                                            anchors.horizontalCenter: parent.horizontalCenter
                                            orientation: Qt.Horizontal
                                            width: previewToolbar.rail.slot_size
                                        }

                                        component PreviewRailReadout: Basic.Control {
                                            id: readout
                                            anchors.horizontalCenter: parent.horizontalCenter
                                            width: implicitBackgroundWidth
                                            height: implicitBackgroundHeight
                                            padding: previewToolbar.rail.content_padding
                                            Accessible.role: Accessible.StaticText
                                            background: PreviewRailShape { color: readout.palette.button }
                                        }

                                        component PreviewRailButton: Basic.ToolButton {
                                            id: railButton
                                            anchors.horizontalCenter: parent.horizontalCenter
                                            width: implicitBackgroundWidth
                                            height: implicitBackgroundHeight
                                            padding: previewToolbar.rail.content_padding
                                            icon.width: previewToolbar.rail.icon_size
                                            icon.height: previewToolbar.rail.icon_size
                                            palette.buttonText: checked ? previewToolbar.palette.highlightedText : previewToolbar.palette.buttonText
                                            icon.color: palette.buttonText
                                            background: PreviewRailShape {
                                                color: railButton.checked ? railButton.palette.highlight
                                                    : railButton.down || railButton.hovered ? railButton.palette.midlight : railButton.palette.button
                                                border.width: railButton.visualFocus ? 1 : 0
                                                border.color: railButton.checked ? railButton.palette.highlightedText : railButton.palette.highlight
                                            }
                                        }

                                        readonly property var slotComponents: ({
                                            status: statusSlot,
                                            frame_rate: frameRateSlot,
                                            speed: speedSlot,
                                            divider: dividerSlot,
                                            guides: guidesSlot,
                                            text_selection: textSelectionSlot
                                        })

                                        Repeater {
                                            model: previewToolbar.rail.slots
                                            delegate: Loader {
                                                required property string modelData
                                                active: modelData !== "text_selection"
                                                    || (previewLoader.item?.textSelectionAvailable ?? false)
                                                visible: active
                                                anchors.horizontalCenter: parent.horizontalCenter
                                                sourceComponent: {
                                                    const component = previewToolColumn.slotComponents[modelData]
                                                    if (!component)
                                                        throw new Error("Unknown preview rail slot: " + modelData)
                                                    return component
                                                }
                                            }
                                        }

                                        Component {
                                            id: statusSlot
                                            PreviewRailReadout {
                                                Accessible.name: backend.previewStatus
                                                ToolTip.visible: statusHover.hovered
                                                ToolTip.text: backend.previewStatus
                                                HoverHandler { id: statusHover }
                                                contentItem: Item {
                                                    ActivityIndicator {
                                                        anchors.centerIn: parent
                                                        width: implicitWidth
                                                        height: implicitHeight
                                                        iconSize: previewToolbar.rail.icon_size
                                                        spinnerSize: previewToolbar.rail.spinner_size
                                                        iconSource: "qrc:/shrimply/icons/" + backend.previewReadyIcon() + ".svg"
                                                        foreground: previewToolbar.palette.buttonText
                                                        busy: backend.previewLoading
                                                    }
                                                }
                                            }
                                        }
                                        Component {
                                            id: frameRateSlot
                                            PreviewRailButton {
                                                id: fpsButton
                                                text: backend.frameRateLabel
                                                Accessible.name: backend.translate("Performance")
                                                checkable: true
                                                Binding on checked { value: backend.performanceInspector }
                                                onClicked: backend.togglePerformanceInspector()
                                                ToolTip.visible: fpsHover.hovered
                                                ToolTip.text: backend.translate("Frame rate")
                                                HoverHandler { id: fpsHover }
                                                contentItem: PreviewRailText {
                                                    text: fpsButton.text
                                                    font.pixelSize: previewToolbar.rail.fps_font_size
                                                    fontSizeMode: Text.HorizontalFit
                                                    minimumPixelSize: 8
                                                    color: fpsButton.palette.buttonText
                                                }
                                            }
                                        }
                                        Component {
                                            id: speedSlot
                                            PreviewRailReadout {
                                                Accessible.name: backend.translate("Playback speed") + " " + backend.playbackSpeedLabel
                                                ToolTip.visible: speedHover.hovered
                                                ToolTip.text: backend.translate("Playback speed")
                                                HoverHandler { id: speedHover }
                                                contentItem: PreviewRailText {
                                                    text: backend.playbackSpeedLabel
                                                    color: previewToolbar.palette.buttonText
                                                }
                                            }
                                        }
                                        Component {
                                            id: dividerSlot
                                            PreviewRailDivider {}
                                        }
                                        Component {
                                            id: guidesSlot
                                            PreviewRailButton {
                                                icon.source: "qrc:/shrimply/icons/ruler-angled-symbolic.svg"
                                                text: backend.translate("Guides")
                                                display: AbstractButton.IconOnly
                                                checkable: true
                                                checked: previewLoader.item ? previewLoader.item.guidesVisible : false
                                                onClicked: if (previewLoader.item) previewLoader.item.guidesVisible = checked
                                            }
                                        }
                                        Component {
                                            id: textSelectionSlot
                                            PreviewRailButton {
                                                id: ocrToggle
                                                readonly property bool recognizing: previewLoader.item?.recognizingText ?? false
                                                text: backend.translate(recognizing ? "Recognizing preview text…" : "Text Selection")
                                                icon.source: "qrc:/shrimply/icons/scanner-symbolic.svg"
                                                display: AbstractButton.IconOnly
                                                checkable: true
                                                Binding on checked { value: previewLoader.item ? previewLoader.item.textSelectionEnabled : false }
                                                onClicked: if (previewLoader.item) previewLoader.item.textSelectionEnabled = checked
                                                Binding {
                                                    target: ocrToggle.contentItem
                                                    property: "opacity"
                                                    value: 0
                                                    when: ocrToggle.recognizing
                                                }
                                                ActivityIndicator {
                                                    anchors.centerIn: ocrToggle
                                                    width: implicitWidth
                                                    height: implicitHeight
                                                    iconSize: previewToolbar.rail.icon_size
                                                    spinnerSize: previewToolbar.rail.spinner_size
                                                    foreground: ocrToggle.palette.buttonText
                                                    busy: ocrToggle.recognizing
                                                    visible: busy
                                                }
                                            }
                                        }
                                        PreviewRailDivider {}
                                        PreviewRailButton {
                                            icon.source: "qrc:/shrimply/icons/document-edit-symbolic.svg"
                                            text: backend.translate("Pen")
                                            display: AbstractButton.IconOnly
                                            checkable: true
                                            Binding on checked { value: previewLoader.item ? previewLoader.item.penToolActive : false }
                                            onClicked: if (checked && previewLoader.item) previewLoader.item.selectPenTool()
                                        }
                                        PreviewRailButton {
                                            icon.source: "qrc:/shrimply/icons/bucket-fill-symbolic.svg"
                                            text: backend.translate("Fill")
                                            display: AbstractButton.IconOnly
                                            checkable: true
                                            Binding on checked { value: previewLoader.item ? previewLoader.item.fillToolActive : false }
                                            onClicked: if (checked && previewLoader.item) previewLoader.item.selectFillTool()
                                        }
                                        PreviewRailButton {
                                            icon.source: "qrc:/shrimply/icons/move-tool-symbolic.svg"
                                            text: backend.translate("Transform")
                                            display: AbstractButton.IconOnly
                                            checkable: true
                                            Binding on checked { value: previewLoader.item ? previewLoader.item.transformToolActive : false }
                                            onClicked: if (checked && previewLoader.item) previewLoader.item.selectTransformTool()
                                        }
                                        PreviewRailButton {
                                            icon.source: "qrc:/shrimply/icons/eraser-symbolic.svg"
                                            text: backend.translate("Eraser")
                                            display: AbstractButton.IconOnly
                                            checkable: true
                                            Binding on checked { value: previewLoader.item ? previewLoader.item.eraserToolActive : false }
                                            onClicked: if (previewLoader.item) previewLoader.item.eraserToolActive = checked
                                        }
                                    }
                                }
                            }

                            Loader {
                                id: previewLoader
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                active: backend.ready
                                sourceComponent: Component {
                                    PreviewSurface {
                                        anchors.fill: parent
                                        fullscreenPreview: window.fullscreenPreview
                                        scopes: scopeSurface
                                        Keys.onPressed: function(event) {
                                            if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
                                                previewContextAnchor.x = 0
                                                previewContextAnchor.y = 0
                                                previewContextMenu.show(false)
                                                event.accepted = true
                                            }
                                        }
                                        TapHandler {
                                            acceptedButtons: Qt.RightButton
                                            onTapped: function(point) {
                                                previewContextAnchor.x = point.position.x
                                                previewContextAnchor.y = point.position.y
                                                previewContextMenu.show(false)
                                            }
                                        }
                                        TapHandler {
                                            acceptedDevices: PointerDevice.TouchScreen | PointerDevice.Stylus
                                            onLongPressed: {
                                                previewContextAnchor.x = point.position.x
                                                previewContextAnchor.y = point.position.y
                                                previewContextMenu.show(true)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        Rectangle {
                            id: scopePane
                            visible: scopeSplit.progress * scopeSplit.openExtent > 0
                            clip: true
                            SplitView.maximumWidth: scopeSplit.stacked ? Infinity
                                : backend.scopesExtent(scopeSplit.total, false, scopeSplit.total)
                            SplitView.maximumHeight: scopeSplit.stacked
                                ? backend.scopesExtent(scopeSplit.total, true, scopeSplit.total) : Infinity
                            Binding {
                                target: scopePane.SplitView
                                property: scopeSplit.stacked ? "preferredHeight" : "preferredWidth"
                                restoreMode: Binding.RestoreNone
                                value: scopeSplit.openExtent * scopeSplit.progress
                                when: !scopeSplit.resizing && !scopeSplit.trackingDivider
                            }
                            color: window.palette.base

                            ScopeSurface {
                                id: scopeSurface
                                width: scopeSplit.stacked || scopeSplit.progress === 1 ? scopePane.width : scopeSplit.openExtent
                                height: !scopeSplit.stacked || scopeSplit.progress === 1 ? scopePane.height : scopeSplit.openExtent
                                parade: window.rgbParade
                            }

                            function openMenu(point, touch) {
                                scopeMenuAnchor.x = point.x
                                scopeMenuAnchor.y = point.y
                                scopeMenu.presentForInput(scopeMenuAnchor, touch)
                            }

                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: function(point) { scopePane.openMenu(point.position, false) }
                            }
                            TapHandler {
                                onLongPressed: scopePane.openMenu(point.position, point.device.type !== PointerDevice.Mouse)
                            }
                            Item { id: scopeMenuAnchor; width: 1; height: 1; visible: false }
                            ButtonGroup { id: scopeModes }
                            AdaptiveMenu {
                                id: scopeMenu
                                pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window
                                MenuItem {
                                    text: backend.translate("Waveform")
                                    checkable: true
                                    checked: !window.rgbParade
                                    ButtonGroup.group: scopeModes
                                    onTriggered: window.rgbParade = false
                                }
                                MenuItem {
                                    text: backend.translate("RGB Parade")
                                    checkable: true
                                    checked: window.rgbParade
                                    ButtonGroup.group: scopeModes
                                    onTriggered: window.rgbParade = true
                                }
                            }
                        }
                    }

                    ToolBar {
                        Layout.fillWidth: true
                        implicitHeight: transportGrid.implicitHeight + topPadding + bottomPadding

                        GridLayout {
                            id: transportGrid
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            columns: 4
                            readonly property bool stacked: backend.transportStacked(width)

                            RowLayout {
                                Layout.row: transportGrid.stacked ? 1 : 0
                                Layout.column: 0
                                Layout.columnSpan: 1
                                Layout.alignment: Qt.AlignLeft
                                ToolButton { icon.source: "qrc:/shrimply/icons/media-seek-backward-symbolic.svg"; onClicked: backend.stepFrame(-1) }
                                ToolButton {
                                    icon.source: backend.playing
                                        ? "qrc:/shrimply/icons/media-playback-pause-symbolic.svg"
                                        : "qrc:/shrimply/icons/media-playback-start-symbolic.svg"
                                    onClicked: backend.togglePlaying()
                                }
                                ToolButton { icon.source: "qrc:/shrimply/icons/media-seek-forward-symbolic.svg"; onClicked: backend.stepFrame(1) }
                            }
                            Slider {
                                Layout.row: 0
                                Layout.column: transportGrid.stacked ? 0 : 1
                                Layout.columnSpan: transportGrid.stacked ? 3 : 1
                                Layout.fillWidth: true
                                from: 0
                                to: Math.max(1, backend.durationFrame)
                                value: backend.positionFrame
                                onPressedChanged: backend.setScrubbing(pressed)
                                onMoved: backend.seekFrame(Math.round(value))
                            }
                            Label {
                                Layout.row: transportGrid.stacked ? 1 : 0
                                Layout.column: transportGrid.stacked ? 1 : 2
                                Layout.columnSpan: transportGrid.stacked ? 3 : 1
                                Layout.fillWidth: transportGrid.stacked
                                horizontalAlignment: transportGrid.stacked ? Text.AlignRight : Text.AlignLeft
                                elide: Text.ElideRight
                                text: backend.timeLabel
                                font.family: backend.fixedFontFamily
                            }
                            ToolButton {
                                Layout.row: 0
                                Layout.column: 3
                                icon.source: window.fullscreenPreview
                                    ? "qrc:/shrimply/icons/view-restore-symbolic.svg"
                                    : "qrc:/shrimply/icons/view-fullscreen-symbolic.svg"
                                text: window.fullscreenPreview ? backend.translate("Exit Fullscreen Preview") : backend.translate("Fullscreen Preview")
                                display: AbstractButton.IconOnly
                                onClicked: window.setPreviewFullscreen(!window.fullscreenPreview)
                            }
                        }
                    }
                }
                }
                Pane {
                    id: inspectorPane
                    parent: editorTop.inspectorOverlay ? editorTop : inspectorSlot
                    padding: 0
                    background: Rectangle {
                        color: Qt.rgba(inspectorPane.palette.window.r, inspectorPane.palette.window.g, inspectorPane.palette.window.b, 1)
                    }
                    layer.enabled: editorTop.inspectorOverlay
                    layer.effect: MultiEffect {
                        shadowEnabled: true
                        shadowColor: inspectorPane.palette.shadow
                        shadowOpacity: 0.3
                        blurMax: 12
                    }
                    visible: window.inspectorVisible && !window.fullscreenPreview
                    width: editorTop.inspectorOverlay ? Math.min(editorTop.inspectorWidth, editorTop.width) : inspectorSlot.width
                    height: parent.height
                    z: 1

                    InspectorView {
                        id: inspectorView
                        categoryBarParent: inspectorCategories
                        compactCategories: window.headerWidth < 560
                        anchors.fill: parent
                        clip: true
                        onError: function(body) {
                            errorDialog.title = backend.translate("Inspector edit failed")
                            errorDialog.text = body
                            errorDialog.open()
                        }
                        onConfirmation: function(body) {
                            inspectorConfirmation.text = body
                            inspectorConfirmation.open()
                        }
                    }
                }
            }

            RowLayout {
                id: timelinePane
                visible: window.timelineVisible && !window.fullscreenPreview
                SplitView.fillWidth: true
                Binding {
                    target: timelinePane.SplitView
                    property: "preferredHeight"
                    restoreMode: Binding.RestoreNone
                    value: backend.splitPaneExtent(verticalSplit.height, verticalSplit.dividerExtent, backend.timelineFraction)
                    when: !verticalSplit.resizing && !verticalSplit.trackingDivider
                }
                SplitView.minimumHeight: 180
                spacing: 0

                Flickable {
                    id: toolRail
                    readonly property int targetSize: 34
                    readonly property int inset: 4
                    readonly property var tools: JSON.parse(backend.timelineTools())
                    readonly property real railWidth: targetSize + 2 * inset

                    Layout.fillHeight: true
                    Layout.preferredWidth: railWidth * (timelineLoader.item ? timelineLoader.item.toolsProgress : 1)
                    visible: Layout.preferredWidth > 0
                    clip: true
                    contentWidth: railWidth
                    contentHeight: toolColumn.height
                    boundsBehavior: Flickable.StopAtBounds
                    flickableDirection: Flickable.VerticalFlick
                    ScrollBar.vertical: ScrollBar {}

                    Column {
                        id: toolColumn
                        width: toolRail.railWidth
                        padding: toolRail.inset
                        spacing: toolRail.inset

                        Repeater {
                            model: toolRail.tools
                            Column {
                                id: entry
                                required property var modelData
                                required property int index
                                spacing: toolRail.inset

                                Rectangle {
                                    visible: entry.index > 0 && entry.modelData.section !== toolRail.tools[entry.index - 1].section
                                    width: toolRail.targetSize
                                    height: 1
                                    color: window.palette.mid
                                }

                                ToolButton {
                                    width: toolRail.targetSize
                                    height: toolRail.targetSize
                                    padding: 0
                                    icon.source: "qrc:/shrimply/icons/" + entry.modelData.icon + ".svg"
                                    icon.width: 16
                                    icon.height: 16
                                    text: entry.modelData.label
                                    display: AbstractButton.IconOnly
                                    checked: (backend.timelineToolMask & (1 << entry.index)) !== 0
                                    Accessible.checkable: true
                                    ToolTip.visible: hovered
                                    ToolTip.text: text
                                    onClicked: backend.activateTimelineTool(entry.index)
                                }
                            }
                        }
                    }
                }

                Loader {
                    id: timelineLoader
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    active: backend.ready
                    sourceComponent: Component {
                        TimelineSurface {
                            anchors.fill: parent
                            focus: true
                        }
                    }
                }

                Loader {
                    Layout.preferredWidth: 54 * (timelineLoader.item ? timelineLoader.item.audioMonitorProgress : 1)
                    clip: true
                    visible: Layout.preferredWidth > 0
                    Layout.fillHeight: true
                    active: backend.ready
                    sourceComponent: Component {
                        AudioMeterSurface { anchors.fill: parent }
                    }
                }
            }
        }
    }


    AdaptiveMenu {
        pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window
        id: previewContextMenu
        property var labels: []
        property bool textSelection: false

        function show(touch) {
            if (!previewLoader.item) return
            textSelection = previewLoader.item.selectTextContext(previewContextAnchor.x, previewContextAnchor.y)
            if (!textSelection) previewLoader.item.cancelPointerInput()
            previewLoader.item.forceActiveFocus()
            labels = textSelection ? [backend.translate("Copy"), backend.translate("Create Selection")] : backend.previewContextLabels()
            updateChecks()
            presentForInput(previewContextAnchor, touch)
        }

        function updateChecks() {
            for (let index = 0; index < count; ++index) {
                const item = itemAt(index)
                if (item) {
                    const state = textSelection ? -1 : backend.previewContextChecked(index)
                    item.checkable = state >= 0
                    item.checked = state === 1
                }
            }
        }

        Instantiator {
            model: previewContextMenu.labels
            delegate: MenuItem {
                required property int index
                required property string modelData
                text: modelData
                checkable: !previewContextMenu.textSelection && backend.previewContextChecked(index) >= 0
                checked: checkable && backend.previewContextChecked(index) === 1
                onTriggered: {
                    if (previewContextMenu.textSelection && previewLoader.item) {
                        if (index === 0) previewLoader.item.copySelectedText()
                        else previewLoader.item.createTextSelection()
                        return
                    }
                    const request = backend.activatePreviewContext(index)
                    if (request > 0 && previewLoader.item)
                        previewLoader.item.captureContextImage(request === 2)
                }
            }
            onObjectAdded: (index, object) => previewContextMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => previewContextMenu.takeItem(index)
        }
    }

    Item {
        id: previewContextAnchor
        parent: previewLoader.item
        width: 1
        height: 1
        visible: false
    }

    Connections {
        target: backend
        function onPreviewControlsVisibleChanged() { previewContextMenu.updateChecks() }
    }

    Connections {
        target: previewLoader.item
        function onPreviewImageSaveRequested() {
            previewLoader.item.saveCapturedImage(backend.showPreviewImageSaveDialog())
        }
        function onPreviewImageCaptureFailed(error) { backend.reportPreviewImageError(error) }
    }

    AdaptiveMenu {
        pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window
        id: timelineTrackAddMenu

        Instantiator {
            model: timelineLoader.item ? timelineLoader.item.trackAddMenuItems : []
            delegate: DelegateChooser {
                role: "kind"
                DelegateChoice {
                    roleValue: 1
                    delegate: MenuItem {
                        required property var modelData
                        text: backend.translate(modelData.label)
                        icon.source: "qrc:/shrimply/icons/" + modelData.icon + ".svg"
                        icon.color: highlighted ? palette.highlightedText : palette.buttonText
                        onTriggered: timelineLoader.item.activateTrackAddMenuItem(modelData.index)
                    }
                }
                DelegateChoice {
                    roleValue: 2
                    delegate: MenuSeparator {}
                }
            }
            onObjectAdded: (index, object) => timelineTrackAddMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => timelineTrackAddMenu.takeItem(index)
        }
    }

    Item {
        id: timelineTrackAddAnchor
        parent: timelineLoader.item
        width: 26
        height: 26
        visible: false
    }

    AdaptiveMenu {
        pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window
        id: timelineContextMenu

        Instantiator {
            model: timelineLoader.item ? timelineLoader.item.contextMenuItems : []
            delegate: DelegateChooser {
                role: "kind"
                DelegateChoice {
                    roleValue: 1
                    delegate: MenuItem {
                        required property var modelData
                        text: modelData.label
                        enabled: modelData.enabled
                        checkable: modelData.checkable
                        checked: modelData.checked
                        icon.source: modelData.icon ? "qrc:/shrimply/icons/" + modelData.icon + ".svg" : ""
                        onTriggered: timelineLoader.item.activateContextMenuItem(modelData.index)
                    }
                }
                DelegateChoice {
                    roleValue: 2
                    delegate: MenuSeparator {}
                }
                DelegateChoice {
                    roleValue: 3
                    delegate: timelineContextControl
                }
            }
            onObjectAdded: (index, object) => timelineContextMenu.insertItem(index, object)
            onObjectRemoved: (index, object) => timelineContextMenu.takeItem(index)
        }
    }

    Item {
        id: timelineContextAnchor
        parent: timelineLoader.item
        width: 1
        height: 1
        visible: false
    }

    Component {
        id: timelineContextControl

        MenuItem {
            id: controlItem
            required property var modelData
            property real currentValue: modelData.value
            implicitWidth: 300
            implicitHeight: controlLayout.implicitHeight + 16

            contentItem: ColumnLayout {
                id: controlLayout
                spacing: 4

                Label {
                    Layout.fillWidth: true
                    text: modelData.label + " — " + Number(controlItem.currentValue.toFixed(1)) + " dB"
                }

                Slider {
                    Layout.fillWidth: true
                    from: modelData.minimum
                    to: modelData.maximum
                    stepSize: modelData.step
                    value: controlItem.currentValue
                    onMoved: {
                        controlItem.currentValue = value
                        timelineLoader.item.setContextMenuControl(modelData.index, value)
                    }
                }
            }
        }
    }

    Connections {
        target: timelineLoader.item
        function onContextMenuRequested(x, y, bottomSheet) {
            timelineContextAnchor.x = x
            timelineContextAnchor.y = y
            timelineContextMenu.present(timelineContextAnchor, bottomSheet)
        }
        function onClipSpeedDialogRequested(title, percentage, minimum, maximum, step) {
            timelineContextMenu.close()
            clipSpeedDialog.title = title
            clipSpeedInput.minimum = minimum
            clipSpeedInput.maximum = maximum
            clipSpeedInput.dragStep = step
            clipSpeedInput.value = percentage
            clipSpeedInput.configureBackend()
            clipSpeedDialog.open()
        }
        function onTrackAddMenuRequested(x, y, bottomSheet) {
            timelineTrackAddAnchor.x = x
            timelineTrackAddAnchor.y = y
            timelineTrackAddMenu.present(timelineTrackAddAnchor, bottomSheet)
        }
        function onTrackImportRequested() {
            const selected = backend.showOpenFileDialog(
                "",
                backend.translate("Import to Track"),
                backend.translate("All files (*)"))
            if (selected.toString().length > 0)
                timelineLoader.item.importTrackFile(selected)
        }
        function onTrackRemuxRequested() { timelineRemuxDialog.open() }
        function onSourceDeletionRequested(path) {
            timelineSourceDeletionDialog.sourcePath = path
            timelineSourceDeletionDialog.open()
        }
        function onSaveFrameRequested() {
            const selected = backend.showFileSaveDialog(
                "",
                backend.translate("Save Selected Frame"),
                backend.translate("PNG image (*.png)"),
                "png")
            if (selected.toString().length > 0)
                timelineLoader.item.saveContextFrame(selected)
        }
        function onContextActionFailed(message) {
            timelineContextError.text = message
            timelineContextError.open()
        }
        function onDeleteTrackRequested(clipCount) {
            timelineDeleteTrackDialog.text = backend.translate("%1 clips are about to be deleted. Are you sure?").arg(clipCount)
            timelineDeleteTrackDialog.open()
        }
    }

    MessageDialog {
        id: timelineContextError
        title: backend.translate("Timeline Action Failed")
        buttons: MessageDialog.Ok
    }

    Dialog {
        id: clipSpeedDialog
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(340, parent.width - 32)
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape
        onAccepted: timelineLoader.item?.finishClipSpeedDialog(true, clipSpeedInput.commitValue())
        onRejected: timelineLoader.item?.finishClipSpeedDialog(false, 0)

        contentItem: NumberPicker {
            id: clipSpeedInput
            digits: 0
            unitName: "%"
            Accessible.name: clipSpeedDialog.title
        }
        footer: DialogButtonBox {
            Button {
                text: backend.translate("Cancel")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: backend.translate("Apply")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
            onRejected: clipSpeedDialog.reject()
            onAccepted: clipSpeedDialog.accept()
        }
    }

    Dialog {
        id: timelineRemuxDialog
        title: backend.translate("Remux MKV/WebM to MP4?")
        modal: true
        anchors.centerIn: parent
        closePolicy: Popup.CloseOnEscape
        onAccepted: timelineLoader.item.confirmTrackRemux(true)
        onRejected: timelineLoader.item.confirmTrackRemux(false)

        contentItem: Label {
            text: backend.translate("MP4 is the supported timeline format. The MP4 will be created beside the source. After import, you can choose whether to delete the original.")
            wrapMode: Text.Wrap
        }
        footer: DialogButtonBox {
            Button {
                text: backend.translate("Cancel")
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: backend.translate("Remux")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
            onRejected: timelineRemuxDialog.reject()
            onAccepted: timelineRemuxDialog.accept()
        }
    }

    Dialog {
        id: timelineSourceDeletionDialog
        property string sourcePath: ""
        title: backend.translate("Delete original file?")
        modal: true
        anchors.centerIn: parent
        closePolicy: Popup.CloseOnEscape
        contentItem: Label {
            text: backend.translate("The file was remuxed. Delete the original to keep only the MP4 copy?") + "\n\n" + timelineSourceDeletionDialog.sourcePath
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        onOpened: keepOriginalButton.forceActiveFocus()
        onAccepted: timelineLoader.item.confirmSourceDeletion(true)
        onRejected: timelineLoader.item.confirmSourceDeletion(false)
        footer: DialogButtonBox {
            Button {
                id: keepOriginalButton
                text: backend.translate("Keep")
                highlighted: true
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
            Button {
                text: backend.translate("Delete")
                DialogButtonBox.buttonRole: DialogButtonBox.AcceptRole
            }
            onRejected: timelineSourceDeletionDialog.reject()
            onAccepted: timelineSourceDeletionDialog.accept()
        }
    }

    MessageDialog {
        id: timelineDeleteTrackDialog
        title: backend.translate("Delete Track?")
        buttons: MessageDialog.Yes | MessageDialog.Cancel
        onAccepted: timelineLoader.item.deleteContextFoldedTrack()
    }

    MessageDialog {
        id: kdenliveDialog
        title: backend.translate("Convert Kdenlive Project?")
        text: backend.translate("Shrimply supports only some Kdenlive features. Unsupported content may be changed or omitted.")
        buttons: MessageDialog.Ok | MessageDialog.Cancel
        onAccepted: backend.confirmKdenlive(true)
        onRejected: backend.confirmKdenlive(false)
    }

    Dialog {
        id: otioDialog
        title: backend.translate("OTIO Project Settings")
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.Ok | Dialog.Cancel
        onAccepted: backend.chooseOtio(true, otioWidth.value, otioHeight.value, fpsNumerator.value, fpsDenominator.value)
        onRejected: backend.chooseOtio(false, 0, 0, 0, 0)

        GridLayout {
            columns: 2
            Label { text: backend.translate("Width") }
            SpinBox { id: otioWidth; from: 1; to: 16384; value: 1920 }
            Label { text: backend.translate("Height") }
            SpinBox { id: otioHeight; from: 1; to: 16384; value: 1080 }
            Label { text: backend.translate("FPS numerator") }
            SpinBox { id: fpsNumerator; from: 1; to: 240000; value: 30 }
            Label { text: backend.translate("FPS denominator") }
            SpinBox { id: fpsDenominator; from: 1; to: 1001; value: 1 }
        }
    }

    MessageDialog {
        id: repairDialog
        title: backend.translate("Project Timing Needs Repair")
        text: backend.translate("Some clips are not aligned to the project frame grid. Fixing them will save a new project without changing the original.")
        buttons: MessageDialog.Ok | MessageDialog.Cancel
        onAccepted: backend.confirmRepair(true)
        onRejected: backend.confirmRepair(false)
    }

    Dialog {
        id: versionDialog
        title: backend.translate("Service Version Mismatch")
        anchors.centerIn: parent
        width: Math.min(480, window.width - 32)
        modal: true
        property string body: ""
        property string matchLabel: ""
        property bool canOpenAnyway: false
        property int choice: 0
        onOpened: choice = 0
        onClosed: backend.confirmVersion(choice)
        contentItem: Label {
            text: versionDialog.body
            wrapMode: Text.Wrap
        }
        footer: DialogButtonBox {
            Button {
                text: backend.translate("Close")
                onClicked: versionDialog.close()
            }
            Button {
                visible: versionDialog.canOpenAnyway
                text: backend.translate("Open Anyway")
                onClicked: { versionDialog.choice = 1; versionDialog.close() }
            }
            Button {
                visible: versionDialog.matchLabel.length > 0
                text: versionDialog.matchLabel
                highlighted: true
                onClicked: { versionDialog.choice = 2; versionDialog.close() }
            }
        }
    }

    MessageDialog {
        id: warningDialog
        title: backend.translate("OTIO imported with limitations")
        buttons: MessageDialog.Ok
        onAccepted: backend.acknowledgeWarnings()
    }

    MessageDialog {
        id: errorDialog
        buttons: MessageDialog.Close
        onAccepted: Qt.quit()
    }

    Popup {
        id: inspectorConfirmation
        property alias text: confirmationLabel.text
        x: Math.round((window.width - width) / 2)
        y: window.height - height - 24
        padding: 12
        modal: false
        closePolicy: Popup.NoAutoClose
        onOpened: confirmationTimer.restart()

        contentItem: Label {
            id: confirmationLabel
        }

        Timer {
            id: confirmationTimer
            interval: 2500
            onTriggered: inspectorConfirmation.close()
        }
    }

    MessageDialog {
        id: audioErrorDialog
        title: backend.translate("Audio playback stopped")
        buttons: MessageDialog.Close
    }

    Shortcut {
        sequence: "Escape"
        enabled: window.fullscreenPreview && !shortcutsWindow.visible && !preferencesWindow.visible
        onActivated: window.setPreviewFullscreen(false)
    }
}
