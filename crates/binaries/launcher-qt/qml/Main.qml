import dev.shrimply.components
import dev.shrimply.editor
import dev.shrimply.preferences
import QtCore
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl as ControlsImpl
import QtQuick.Effects
import QtQuick.Layouts
import dev.shrimply.launcher

DesktopWindow {
    id: window

    width: 760
    height: 560
    minimumWidth: 560
    minimumHeight: 420
    visible: true
    title: backend.text("Shrimply")
    extendContentIntoHeader: true

    readonly property int sidebarWidth: 172
    readonly property int pageMargin: 16

    LauncherBackend {
        id: backend
    }

    Component.onCompleted: Qt.callLater(function() {
        if (backend.openRequestedEditor()) return
        switch (backend.requestedProjectDialog()) {
        case "new-project": createDialog.open(); break
        case "open-project": backend.chooseProject(); break
        }
    })

    Connections {
        target: backend

        function onShowError(heading, body) {
            errorDialog.dump = ""
            errorDialog.title = heading
            errorBody.text = body
            errorDialog.open()
        }
        function onEditorStarted() {
            window.hide()
        }

        function onEditorCanceled() {
            window.show()
            window.requestActivate()
        }

        function onEditorFinished() {
            Qt.quit()
        }

        function onEditorStopped(message, dump) {
            window.show()
            window.requestActivate()
            errorDialog.title = backend.text("Editor Stopped Unexpectedly")
            errorBody.text = message
            errorDialog.dump = dump
            errorDialog.open()
        }

    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        ColumnLayout {
            Layout.minimumWidth: window.sidebarWidth
            Layout.maximumWidth: window.sidebarWidth
            Layout.fillHeight: true
            Layout.margins: window.pageMargin
            Layout.bottomMargin: 8
            spacing: 12

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 4
                Layout.topMargin: 4
                spacing: 8
                Image {
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                    source: "qrc:/shrimply/icons/dev.shrimply.Shrimply.svg"
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        text: window.title
                        font.bold: true
                    }
                    Label {
                        Layout.fillWidth: true
                        wrapMode: Text.WrapAnywhere
                        text: backend.version()
                        opacity: 0.7
                    }
                }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: backend.sources
                delegate: ItemDelegate {
                    required property var modelData
                    width: ListView.view.width
                    implicitHeight: Math.max(34, implicitContentHeight + topPadding + bottomPadding)
                    text: modelData.name
                    display: AbstractButton.TextBesideIcon
                    icon.source: "qrc:/shrimply/icons/" + modelData.icon + ".svg"
                    icon.width: 16
                    icon.height: 16
                    spacing: 8
                    leftPadding: 16
                    topPadding: 4
                    bottomPadding: 4
                    highlighted: backend.selectedSource === modelData.url
                    ToolTip.visible: hovered && modelData.url.startsWith("http")
                    ToolTip.text: modelData.url
                    onClicked: backend.selectSource(modelData.url)
                }
            }
            ToolButton {
                Layout.bottomMargin: 4
                text: backend.text("Settings")
                display: AbstractButton.IconOnly
                icon.source: "qrc:/shrimply/icons/applications-system-symbolic.svg"
                ToolTip.visible: hovered
                ToolTip.text: text
                onClicked: preferencesWindow.openPreferences()
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.topMargin: window.pageMargin
            Layout.rightMargin: window.pageMargin
            Layout.bottomMargin: window.pageMargin
            spacing: 10

            Label {
                text: backend.text("Projects")
                font.pixelSize: 24
                font.weight: Font.DemiBold
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 4
                TextField {
                    id: search
                    Layout.fillWidth: true
                    leftPadding: 8
                    rightPadding: 8
                    placeholderText: backend.text("Search Projects")
                    selectByMouse: true
                    onTextChanged: backend.setSearch(text)
                }
                ToolButton {
                    text: backend.text("Create Project")
                    display: AbstractButton.IconOnly
                    icon.source: "qrc:/shrimply/icons/list-add-symbolic.svg"
                    ToolTip.visible: hovered
                    ToolTip.text: text
                    onClicked: createDialog.open()
                }
                ToolButton {
                    text: backend.text("Open Project")
                    display: AbstractButton.IconOnly
                    icon.source: "qrc:/shrimply/icons/document-open-symbolic.svg"
                    ToolTip.visible: hovered
                    ToolTip.text: text
                    onClicked: backend.chooseProject()
                }
            }
            ListView {
                id: projects
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.leftMargin: -4
                Layout.rightMargin: -4
                clip: true
                model: backend.projects
                spacing: 4
                onModelChanged: positionViewAtBeginning()
                ScrollBar.vertical: ScrollBar { id: projectScrollBar }

                delegate: ItemDelegate {
                    id: project
                    required property var modelData
                    width: projects.width - (projects.contentHeight > projects.height ? projectScrollBar.width : 0)
                    leftInset: 4
                    rightInset: 4
                    topInset: 3
                    bottomInset: 3
                    leftPadding: 16
                    rightPadding: options.width + 16
                    verticalPadding: 10
                    spacing: 12
                    text: modelData.name
                    Accessible.description: modelData.subtitle
                    icon.source: modelData.remote ? "qrc:/shrimply/icons/folder-remote-symbolic.svg"
                                                  : "qrc:/shrimply/icons/folder-symbolic.svg"
                    onClicked: backend.openListedProject(modelData.key)

                    background: Rectangle {
                        readonly property color face: Qt.tint(project.palette.window, project.palette.button)
                        readonly property color ink: project.palette.text
                        radius: 6
                        color: Qt.tint(face, Qt.rgba(ink.r, ink.g, ink.b,
                            project.down ? 0.08 : project.hovered ? 0.04 : 0))
                        layer.enabled: GraphicsInfo.api !== GraphicsInfo.Software
                            && Application.styleHints.accessibility.contrastPreference !== Qt.HighContrast
                        layer.effect: MultiEffect {
                            shadowEnabled: true
                            shadowColor: "#20000000"
                            shadowVerticalOffset: 1
                            shadowBlur: 0.65
                            blurMax: 4
                        }
                    }
                    contentItem: RowLayout {
                        spacing: project.spacing
                        ControlsImpl.IconImage {
                            source: project.icon.source
                            color: project.palette.text
                            Layout.preferredWidth: 16
                            Layout.preferredHeight: 16
                            fillMode: Image.PreserveAspectFit
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Label {
                                Layout.fillWidth: true
                                text: project.text
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                font.weight: Font.DemiBold
                            }
                            Label {
                                Layout.fillWidth: true
                                visible: text.length > 0
                                text: project.modelData.subtitle
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: project.palette.placeholderText
                            }
                        }
                    }

                    ToolButton {
                        id: options
                        anchors.right: parent.right
                        anchors.rightMargin: 6
                        anchors.verticalCenter: parent.verticalCenter
                        text: backend.text("Project options")
                        display: AbstractButton.IconOnly
                        icon.source: "qrc:/shrimply/icons/view-more-symbolic.svg"
                        ToolTip.visible: hovered
                        ToolTip.text: text
                        MenuInput { id: rowMenuInput }
                        onClicked: {
                            projectMenu.project = project.modelData
                            projectMenu.pointerOffsetY = height
                            projectMenu.presentForInput(options, rowMenuInput.takeTouch())
                        }
                    }
                }
                Label {
                    parent: projects
                    anchors.centerIn: parent
                    visible: projects.count === 0
                    text: backend.text(search.text.trim().length ? "No Matching Projects" : "No Projects")
                }
            }
        }
    }

    EditorBackend {
        id: settingsBackend
    }

    PreferencesWindow {
        id: preferencesWindow
        backend: settingsBackend
        owner: window
        onSettingsClosed: backend.reloadProjects()
    }

    Shortcut {
        sequence: StandardKey.Preferences
        onActivated: preferencesWindow.openPreferences()
    }

    AdaptiveMenu {
        id: projectMenu
        property var project: ({})
        pointerPopupType: Qt.platform.os === "windows" ? Popup.Item : Popup.Window

        Action {
            text: backend.text("Project Information")
            onTriggered: {
                errorDialog.dump = ""
                errorDialog.title = projectMenu.project.name
                errorBody.text = projectMenu.project.details
                errorDialog.open()
            }
        }
        Action {
            text: backend.text("Show in Files")
            enabled: Boolean(projectMenu.project.cached)
            onTriggered: Qt.openUrlExternally(projectMenu.project.folder)
        }
        Action {
            text: backend.text("Restart Local Service")
            enabled: Boolean(projectMenu.project.cached)
            onTriggered: backend.manageListedProject(projectMenu.project.key, false)
        }
        Action {
            text: backend.text("Delete Project…")
            onTriggered: {
                deleteDialog.projectKey = projectMenu.project.key
                deleteDialog.title = projectMenu.project.name
                deleteMessage.text = backend.text(projectMenu.project.remote
                    ? "Delete this project from the server for everyone?"
                    : "Permanently delete this project file?")
                deleteDialog.open()
            }
        }
    }

    Dialog {
        id: deleteDialog
        property string projectKey
        anchors.centerIn: parent
        modal: true
        width: Math.min(460, window.width - 48)
        standardButtons: Dialog.Cancel | Dialog.Discard
        onOpened: standardButton(Dialog.Discard).text = backend.text("Delete Project")
        onDiscarded: backend.manageListedProject(projectKey, true)
        Label {
            id: deleteMessage
            wrapMode: Text.Wrap
        }
    }

    Dialog {
        id: errorDialog
        anchors.centerIn: parent
        width: Math.min(460, window.width - 48)
        modal: true
        property url dump
        onClosed: dump = ""

        footer: DialogButtonBox {
            standardButtons: DialogButtonBox.Close
            Button {
                text: backend.text("Show Dump")
                visible: errorDialog.dump.toString().length > 0
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: {
                    if (!Qt.openUrlExternally(errorDialog.dump)) {
                        errorBody.text = backend.text("Could not open the crash dump") + "\n" + errorDialog.dump
                    }
                }
            }
        }

        Label {
            id: errorBody
            width: parent.width
            wrapMode: Text.Wrap
        }
    }

    Dialog {
        id: createDialog
        anchors.centerIn: parent
        width: Math.min(500, window.width - 48)
        modal: true
        title: backend.text("Create Project")
        onOpened: {
            projectDestination.model = backend.projectServers(true)
            projectDestination.currentIndex = 0
        }

        contentItem: ColumnLayout {
            spacing: 12

            ControlRow {
                label: "Location"
                AdaptiveComboBox {
                    id: projectDestination
                    enabled: count > 1
                }
            }

            ControlRow {
                label: "Project Name"
                TextField {
                    id: projectName
                    text: backend.text("Untitled Project")
                    selectByMouse: true
                }
            }

            Label {
                text: backend.text("Project Settings")
                font.bold: true
            }

            ProjectSettingsSelector {
                id: settings
                Layout.fillWidth: true
                creating: true
            }

            Button {
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: 8
                text: backend.text("Create Project")
                highlighted: true
                enabled: projectName.text.trim().length > 0
                onClicked: {
                    createDialog.close()
                    backend.requestCreateProject(
                        projectName.text.trim(), settings.projectWidth, settings.projectHeight,
                        settings.frameRate,
                        projectDestination.currentIndex > 0 ? projectDestination.currentText : "")
                }
            }
        }
    }
}
