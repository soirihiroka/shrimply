pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import dev.shrimply.components
import dev.shrimply.inspector

Item {
    id: root
    implicitWidth: backend.minimumWidth()
    required property Item categoryBarParent
    property bool compactCategories: false
    property bool projectDialog: false
    property int externalCategory: -1

    function syncCategory() {
        if (backend.ready && externalCategory >= 0 && backend.activeCategory !== externalCategory)
            backend.activateCategory(externalCategory)
    }
    onExternalCategoryChanged: syncCategory()
    readonly property var mediaBinActions: root.refreshed(backend.mediaBinActions())
    readonly property bool mediaBin: mediaBinActions.length > 0
    readonly property string previewIdentity: {
        const active = backend.activeCategory
        return active >= 0 ? root.refreshed(backend.previewIdentity()) : ""
    }
    readonly property int expressionDiagnosticDebounce:
        backend.expressionDiagnosticDebounce()
    signal error(string body)
    signal confirmation(string body)

    function closeFileMenus() {
        fileRowMenu?.close()
        replacementMenu?.close()
        replacementDialog?.close()
        fileDetails?.close()
    }

    onVisibleChanged: if (!visible) {
        closeFileMenus()
        infoWindow.close()
    }
    onMediaBinChanged: if (!mediaBin) closeFileMenus()
    onPreviewIdentityChanged: if (infoWindow.visible) infoWindow.close()

    function refreshed(value) {
        const revision = backend.revision
        return revision >= 0 ? value : value
    }

    function expressionDiagnostic(source) {
        return backend.expressionDiagnostic(source)
    }

    function iconUrl(name) {
        return name.length > 0 ? "qrc:/shrimply/icons/" + name + ".svg" : ""
    }

    ProjectSettingsBackend { id: projectSettingsDraft }

    InspectorBackend {
        id: backend
        projectDialog: root.projectDialog
        onReadyChanged: root.syncCategory()
        onShowError: function(body) { root.error(body) }
        onShowConfirmation: function(body) { root.confirmation(body) }
        onOpenPath: function(url) { Qt.openUrlExternally(url) }
    }

    DesktopWindow {
        id: infoWindow
        title: ComponentTranslations.text("Info")
        transientParent: root.Window.window
        modality: Qt.WindowModal
        dialogWindow: true
        showHeader: true
        width: 540
        height: 550
        minimumWidth: 320
        minimumHeight: 240

        Shortcut {
            sequence: "Escape"
            enabled: infoWindow.visible
            onActivated: infoWindow.close()
        }
    }

    Menu {
        id: fileRowMenu
        parent: Overlay.overlay
        property var file: null
        property point rowPosition: Qt.point(0, 0)

        function showAt(row, anchor, point) {
            const selected = JSON.parse(backend.mediaFileProperties(row))
            if (selected.error) {
                root.error(selected.error)
                return
            }
            file = selected
            rowPosition = anchor.mapToItem(parent, point.x, point.y)
            popup(parent, rowPosition.x, rowPosition.y)
        }

        function activate(action) {
            const selected = file
            const position = rowPosition
            const parentItem = parent
            close()
            Qt.callLater(function() {
                if (!root.visible || !root.mediaBin)
                    return
                switch (action.id) {
                case "rename":
                case "properties":
                    fileDetails.showAt(action, selected, position)
                    break
                case "replace_source":
                    if (selected.replacement_files === null) {
                        replacementDialog.renameToken = selected.rename_token
                        replacementDialog.title = action.label
                        replacementDialog.open()
                    } else {
                        replacementMenu.file = selected
                        replacementMenu.popup(parentItem, position.x, position.y)
                    }
                    break
                }
            })
        }

        Instantiator {
            model: JSON.parse(backend.mediaFileActions())
            delegate: MenuItem {
                required property var modelData
                text: modelData.label
                onTriggered: fileRowMenu.activate(modelData)
            }
            onObjectAdded: function(index, object) { fileRowMenu.insertItem(index, object) }
            onObjectRemoved: function(index, object) { fileRowMenu.removeItem(object) }
        }
    }

    function replaceMediaSource(token, source, useBlob) {
        const error = backend.replaceMediaFile(token, source, useBlob)
        if (error.length !== 0)
            root.error(error)
    }

    FileDialog {
        id: replacementDialog
        property string renameToken: ""
        onAccepted: root.replaceMediaSource(renameToken, selectedFile.toString(), false)
    }

    Menu {
        id: replacementMenu
        property var file: null
        readonly property var files: file?.replacement_files ?? []
        MenuItem {
            text: ComponentTranslations.text("No compatible project files")
            visible: replacementMenu.files.length === 0
            enabled: false
        }
        Instantiator {
            model: replacementMenu.files
            delegate: MenuItem {
                required property string modelData
                text: modelData
                onTriggered: root.replaceMediaSource(replacementMenu.file.rename_token, modelData, true)
            }
            onObjectAdded: function(index, object) { replacementMenu.insertItem(index, object) }
            onObjectRemoved: function(index, object) { replacementMenu.removeItem(object) }
        }
    }

    Popup {
        id: fileDetails
        parent: Overlay.overlay
        width: parent ? Math.min(320, parent.width - 2 * margins) : 320
        margins: 8
        padding: 12
        focus: true
        modal: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        property var file: null
        property bool renaming: false
        property string heading: ""
        property string failure: ""

        function showAt(action, selected, position) {
            file = selected
            renaming = action.id === "rename"
            heading = action.label
            x = position.x
            y = position.y
            open()
        }

        function save() {
            if (!file || !renaming || filePath.text.length === 0)
                return
            if (filePath.text !== file.path) {
                failure = backend.renameMediaFile(file.rename_token, filePath.text)
                if (failure.length !== 0)
                    return
            }
            close()
        }

        onOpened: if (renaming) {
            filePath.forceActiveFocus()
            filePath.select(file.selection_start, file.selection_end)
        }
        onClosed: {
            file = null
            failure = ""
        }

        contentItem: ColumnLayout {
            spacing: 6
            Label {
                text: fileDetails.heading
                font.bold: true
            }
            SingleLineTextInput {
                id: filePath
                visible: fileDetails.renaming
                Layout.fillWidth: true
                value: fileDetails.file?.path ?? ""
                Accessible.name: ComponentTranslations.text("Project Path")
                onAccepted: fileDetails.save()
            }
            Label {
                Layout.fillWidth: true
                visible: fileDetails.renaming && text.length > 0
                text: fileDetails.failure
                wrapMode: Text.Wrap
            }
            Repeater {
                model: fileDetails.renaming || !fileDetails.file ? []
                    : [{ label: ComponentTranslations.text("Project Path"), value: fileDetails.file.path }]
                        .concat(fileDetails.file.fields)
                delegate: RowLayout {
                    id: metadata
                    required property var modelData
                    Label { text: metadata.modelData.label }
                    Label {
                        Layout.fillWidth: true
                        text: metadata.modelData.value
                        elide: Text.ElideMiddle
                        ToolTip.visible: metadataHover.hovered && truncated
                        ToolTip.text: text
                        HoverHandler { id: metadataHover }
                    }
                }
            }
            Button {
                Layout.alignment: Qt.AlignRight
                text: ComponentTranslations.text(fileDetails.renaming ? "Save" : "Close")
                enabled: !fileDetails.renaming || filePath.text.length > 0
                onClicked: fileDetails.renaming ? fileDetails.save() : fileDetails.close()
            }
        }
    }

    Timer {
        interval: 50
        repeat: true
        running: root.visible
        triggeredOnStart: true
        onTriggered: {
            if (backend.targetChangePending())
                root.forceActiveFocus(Qt.OtherFocusReason)
            backend.poll(inspectorScroll.contentItem.contentY)
        }
    }

    Label {
        anchors.centerIn: parent
        visible: !backend.ready
        text: ComponentTranslations.text("Loading inspector…")
        opacity: 0.65
    }

    RowLayout {
        parent: root.categoryBarParent
        visible: !!root.categoryBarParent && backend.ready && !root.mediaBin
        spacing: 2

        ButtonGroup { id: categories }
        Repeater {
            model: {
                const revision = backend.documentRevision
                return revision >= 0 ? backend.categoryKeys() : []
            }
            ToolButton {
                required property int index
                readonly property string categoryIconName: root.refreshed(
                    backend.categoryIcon(index))
                checkable: true
                ButtonGroup.group: categories
                checked: index === backend.activeCategory
                text: root.refreshed(backend.categoryLabel(index))
                icon.source: root.iconUrl(categoryIconName)
                display: root.compactCategories ? AbstractButton.IconOnly : AbstractButton.TextBesideIcon
                icon.width: 16
                icon.height: 16
                spacing: 6
                ToolTip.visible: hovered && root.compactCategories
                ToolTip.text: text
                onClicked: backend.activateCategory(index)
            }
        }
    }

    DropArea {
        anchors.fill: parent
        enabled: root.mediaBin
        z: 1
        onEntered: function(drag) { drag.accepted = drag.hasUrls }
        onDropped: function(drop) {
            if (drop.hasUrls && backend.dropMediaBinFiles(drop.urls.map(url => url.toString())))
                drop.accept(Qt.CopyAction)
        }
    }

    ColumnLayout {
        anchors.fill: parent
        visible: backend.ready
        spacing: 0

        RowLayout {
            visible: root.mediaBin
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 8
            Layout.topMargin: 4
            TextField {
                id: fileSearch
                Layout.fillWidth: true
                placeholderText: ComponentTranslations.text("Search files")
                selectByMouse: true
            }
            ToolButton {
                id: addFiles
                icon.source: root.iconUrl("plus-symbolic")
                display: AbstractButton.IconOnly
                text: ComponentTranslations.text("Add to Media Bin")
                ToolTip.visible: hovered
                ToolTip.text: text
                onClicked: fileActions.popup(addFiles, 0, addFiles.height)
                Menu {
                    id: fileActions
                    Instantiator {
                        model: root.mediaBinActions
                        delegate: MenuItem {
                            required property int index
                            required property string modelData
                            text: modelData
                            onTriggered: backend.triggerControlAction(0, 0, index)
                        }
                        onObjectAdded: function(index, object) { fileActions.insertItem(index, object) }
                        onObjectRemoved: function(index, object) { fileActions.removeItem(object) }
                    }
                }
            }
        }

        Item {
            id: inspectorBody
            Layout.fillWidth: true
            Layout.fillHeight: true

            Item {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 12
                height: Math.min(width * 9 / 16, inspectorBody.height)
                visible: root.previewIdentity.length > 0

                Image {
                    id: previewImage
                    anchors.fill: parent
                    fillMode: Image.PreserveAspectFit
                    source: root.previewIdentity.length ? root.refreshed(backend.previewImage()) : ""
                }
                Label {
                    id: previewText
                    anchors.fill: parent
                    anchors.margins: 32
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: previewImage.status === Image.Error
                        ? ComponentTranslations.text("No preview available")
                        : root.refreshed(backend.previewText())
                }
                BusyIndicator {
                    anchors.centerIn: parent
                    running: parent.visible && previewImage.status !== Image.Ready && previewText.text.length === 0
                    visible: running
                }
                ToolButton {
                    anchors.top: parent.top
                    anchors.right: parent.right
                    text: infoWindow.title
                    icon.source: root.iconUrl("info-outline-symbolic")
                    icon.width: 16
                    icon.height: 16
                    display: AbstractButton.IconOnly
                    ToolTip.visible: hovered
                    ToolTip.text: text
                    onClicked: {
                        infoWindow.show()
                        infoWindow.raise()
                        infoWindow.requestActivate()
                    }
                }
            }
        }

        ScrollView {
            id: inspectorScroll
            parent: root.previewIdentity.length ? infoWindow.contentItem : inspectorBody
            anchors.fill: parent
            leftPadding: root.mediaBin ? 0 : 16
            rightPadding: leftPadding
            topPadding: 4
            bottomPadding: 12
            contentWidth: availableWidth

            TapHandler {
                enabled: root.mediaBin
                acceptedButtons: Qt.RightButton
                onTapped: function(eventPoint) {
                    const position = eventPoint.position
                    Qt.callLater(function() {
                        if (!fileRowMenu.visible && !fileDetails.visible && !replacementMenu.visible)
                            fileActions.popup(inspectorScroll, position.x, position.y)
                    })
                }
            }

            Connections {
                target: backend
                function onDocumentRevisionChanged() {
                    Qt.callLater(function() {
                        inspectorScroll.contentItem.contentY = backend.scrollPosition
                        inspectorScroll.contentItem.returnToBounds()
                    })
                }
            }

            Column {
                width: inspectorScroll.availableWidth
                spacing: 8

                Repeater {
                    model: {
                        const revision = backend.documentRevision
                        return revision >= 0 ? backend.itemKeys(backend.activeCategory) : []
                    }

                    Loader {
                        id: itemLoader
                        required property int index
                        readonly property int categoryIndex: backend.activeCategory
                        readonly property int revision: backend.revision
                        readonly property bool card: root.refreshed(
                            backend.itemIsCard(categoryIndex, index))
                        readonly property string identity: card ? root.refreshed(
                            backend.itemIdentity(categoryIndex, index)) : ""
                        width: parent.width
                        sourceComponent: card ? cardComponent : flatComponent

                        Component {
                            id: flatComponent
                            Loader {
                                width: itemLoader.width
                                sourceComponent: controlList
                                onLoaded: {
                                    item.categoryIndex = Qt.binding(function() {
                                        return itemLoader.categoryIndex
                                    })
                                    item.itemIndex = Qt.binding(function() {
                                        return itemLoader.index
                                    })
                                }
                            }
                        }

                        Component {
                            id: cardComponent
                            InspectorCard {
                                id: card
                                readonly property string identity: itemLoader.identity
                                property string loadedBodyIdentity: ""
                                autoToggleExpansion: false
                                accented: root.refreshed(backend.itemFocused(
                                    itemLoader.categoryIndex, itemLoader.index))
                                title: root.refreshed(backend.itemTitle(
                                    itemLoader.categoryIndex, itemLoader.index))
                                resetVisible: root.refreshed(backend.itemResetAvailable(
                                    itemLoader.categoryIndex, itemLoader.index))
                                expanded: root.refreshed(backend.itemExpanded(
                                    itemLoader.categoryIndex, itemLoader.index))
                                onExpandedRequested: function(expanded) {
                                    backend.setItemExpanded(itemLoader.categoryIndex,
                                        itemLoader.index, expanded)
                                }
                                onExpandedChanged: if (expanded)
                                    loadedBodyIdentity = identity
                                onIdentityChanged: {
                                    loadedBodyIdentity = ""
                                    const pendingIdentity = identity
                                    Qt.callLater(function() {
                                        if (card.identity === pendingIdentity && card.expanded)
                                            card.loadedBodyIdentity = pendingIdentity
                                    })
                                }
                                onResetRequested: backend.resetItem(
                                    itemLoader.categoryIndex, itemLoader.index)
                                onFocusRequested: function(focusedItem, bodyClicked) {
                                    focusPreview(focusedItem, bodyClicked)
                                }

                                function focusPreview(focusedItem, bodyClicked) {
                                    if (!backend.itemFocusAvailable(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        return
                                    if (!bodyClicked) {
                                        backend.focusItem(
                                            itemLoader.categoryIndex, itemLoader.index)
                                        return
                                    }
                                    while (focusedItem && focusedItem !== card) {
                                        if (focusedItem.inspectorControlIndex !== undefined) {
                                            backend.focusControl(itemLoader.categoryIndex,
                                                itemLoader.index,
                                                focusedItem.inspectorControlIndex)
                                            return
                                        }
                                        focusedItem = focusedItem.parent
                                    }
                                    backend.focusItemBody(
                                        itemLoader.categoryIndex, itemLoader.index)
                                }

                                beforeReset: RowLayout {
                                    spacing: 4
                                    Switch {
                                        visible: root.refreshed(backend.itemHasToggle(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        checked: root.refreshed(backend.itemToggleActive(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        ToolTip.visible: hovered
                                        ToolTip.text: root.refreshed(backend.itemToggleTooltip(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        onToggled: backend.setItemToggle(
                                            itemLoader.categoryIndex, itemLoader.index, checked)
                                    }
                                    ToolButton {
                                        visible: root.refreshed(backend.itemHasButtonToggle(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        checkable: true
                                        checked: root.refreshed(backend.itemButtonToggleActive(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        icon.source: root.iconUrl(root.refreshed(backend.itemButtonToggleIcon(
                                            itemLoader.categoryIndex, itemLoader.index)))
                                        ToolTip.visible: hovered
                                        ToolTip.text: root.refreshed(
                                            backend.itemButtonToggleTooltip(
                                                itemLoader.categoryIndex, itemLoader.index))
                                        onToggled: backend.setItemButtonToggle(
                                            itemLoader.categoryIndex, itemLoader.index, checked)
                                    }
                                }

                                afterReset: RowLayout {
                                    spacing: 4
                                    Repeater {
                                        model: root.refreshed(backend.itemActionCount(
                                            itemLoader.categoryIndex, itemLoader.index))
                                        ToolButton {
                                            required property int index
                                            enabled: root.refreshed(
                                                backend.itemActionSensitive(
                                                    itemLoader.categoryIndex,
                                                    itemLoader.index, index))
                                            icon.source: root.iconUrl(root.refreshed(backend.itemActionIcon(
                                                itemLoader.categoryIndex,
                                                itemLoader.index, index)))
                                            ToolTip.visible: hovered
                                            ToolTip.text: root.refreshed(
                                                backend.itemActionTooltip(
                                                    itemLoader.categoryIndex,
                                                    itemLoader.index, index))
                                            onClicked: backend.triggerItemAction(
                                                itemLoader.categoryIndex, itemLoader.index, index)
                                        }
                                    }
                                }

                                Loader {
                                    Layout.fillWidth: true
                                    sourceComponent: card.identity.length > 0
                                            && card.loadedBodyIdentity === card.identity
                                        ? controlList : undefined
                                    onLoaded: {
                                        item.categoryIndex = Qt.binding(function() {
                                            return itemLoader.categoryIndex
                                        })
                                        item.itemIndex = Qt.binding(function() {
                                            return itemLoader.index
                                        })
                                    }
                                }
                                Component.onCompleted: if (expanded)
                                    loadedBodyIdentity = identity
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: controlList
        ColumnLayout {
            id: controlColumn
            property int categoryIndex: 0
            property int itemIndex: 0
            spacing: 8

            Repeater {
                model: root.refreshed(
                    backend.controlCount(parent.categoryIndex, parent.itemIndex))
                Loader {
                    id: controlLoader
                    required property int index
                    readonly property int inspectorControlIndex: index
                    readonly property int categoryIndex: controlColumn.categoryIndex
                    readonly property int itemIndex: controlColumn.itemIndex
                    readonly property int kind: root.refreshed(backend.controlKind(
                        categoryIndex, itemIndex, index))
                    readonly property string label: root.refreshed(backend.controlLabel(
                        categoryIndex, itemIndex, index))
                    readonly property bool transformLive: root.refreshed(
                        backend.controlTransformLive(categoryIndex, itemIndex, index))
                    readonly property int rowRole: root.refreshed(
                        backend.controlRowRole(categoryIndex, itemIndex, index))
                    readonly property bool inlineRowPrimary:
                        rowRole === InspectorBackend.Primary
                    readonly property bool inlineRowTail:
                        rowRole === InspectorBackend.Auxiliary
                        || rowRole === InspectorBackend.TrailingAction
                    readonly property string value: {
                        const revision = kind === InspectorBackend.AudioCache
                            || kind === InspectorBackend.VisualCache
                            ? backend.documentRevision + backend.cacheRevision
                            : backend.revision
                        return revision >= 0 ? backend.controlValue(
                            categoryIndex, itemIndex, index) : ""
                    }
                    readonly property bool editable: root.refreshed(backend.controlEditable(
                        categoryIndex, itemIndex, index))
                    readonly property bool sensitive: {
                        const revision = kind === InspectorBackend.Analysis
                            ? backend.documentRevision + backend.analysisRevision
                            : kind === InspectorBackend.AudioCache
                            || kind === InspectorBackend.AudioCachePreset
                            || kind === InspectorBackend.VisualCache
                            || kind === InspectorBackend.VisualCacheQuality
                            ? backend.documentRevision + backend.cacheRevision
                            : backend.revision
                        return revision >= 0 && backend.controlSensitive(
                            categoryIndex, itemIndex, index)
                    }
                    visible: !inlineRowTail && root.refreshed(
                        backend.controlVisible(categoryIndex, itemIndex, index))
                        && (!root.mediaBin || (index >= root.mediaBinActions.length
                            && root.refreshed(backend.mediaBinMatches(index, fileSearch.text))))
                    enabled: kind === InspectorBackend.ReadOnly
                        || kind === InspectorBackend.Selector
                        || kind === InspectorBackend.Performance
                        || kind === InspectorBackend.InfoHeading
                        || kind === InspectorBackend.InfoArtwork
                        || kind === InspectorBackend.FileLocation
                        || kind === InspectorBackend.InfoLoading
                        || kind === InspectorBackend.Action
                        || kind === InspectorBackend.Analysis
                        ? sensitive : editable && sensitive
                    Layout.fillWidth: true
                    Layout.leftMargin: root.mediaBin ? 16 : 0
                    Layout.rightMargin: Layout.leftMargin
                    sourceComponent: inlineRowTail ? null
                        : root.mediaBin ? (visible ? mediaFileControl : null)
                        : kind === InspectorBackend.Boolean ? booleanControl
                        : kind === InspectorBackend.Number ? numberControl
                        : kind === InspectorBackend.Fraction ? fractionControl
                        : kind === InspectorBackend.Text ? textControl
                        : kind === InspectorBackend.Tags ? tagsControl
                        : kind === InspectorBackend.MultilineText ? multilineControl
                        : kind === InspectorBackend.ReadOnly ? readOnlyControl
                        : kind === InspectorBackend.Color ? colorControl
                        : kind === InspectorBackend.LayeredColor ? layeredColorControl
                        : kind === InspectorBackend.LayeredText ? layeredTextControl
                        : kind === InspectorBackend.LayeredDrawing ? layeredDrawingControl
                        : kind === InspectorBackend.FontFamilies ? fontFamiliesControl
                        : kind === InspectorBackend.Selector
                            || kind === InspectorBackend.AudioCachePreset
                            || kind === InspectorBackend.VisualCacheQuality
                            ? selectorControl
                        : kind === InspectorBackend.Vector2 ? vector2Control
                        : kind === InspectorBackend.Vector3 ? vector3Control
                        : kind === InspectorBackend.LayeredNumber ? layeredNumberControl
                        : kind === InspectorBackend.LayeredVector2 ? layeredVector2Control
                        : kind === InspectorBackend.LayeredVector3 ? layeredVector3Control
                        : kind === InspectorBackend.ProjectSettings ? projectSettingsControl
                        : kind === InspectorBackend.Performance ? performanceControl
                        : kind === InspectorBackend.LayeredBoolean ? layeredBooleanControl
                        : kind === InspectorBackend.LayeredSelector ? layeredSelectorControl
                        : kind === InspectorBackend.AudioCache ? progressControl
                        : kind === InspectorBackend.VisualCache ? progressControl
                        : kind === InspectorBackend.Analysis ? progressControl
                        : kind === InspectorBackend.ModifierMenu ? audioModifierMenuControl
                        : kind === InspectorBackend.TtsEditor ? ttsEditorControl
                        : kind === InspectorBackend.BeatDetection ? beatDetectionControl
                        : kind === InspectorBackend.InfoHeading ? infoHeadingControl
                        : kind === InspectorBackend.InfoArtwork ? infoArtworkControl
                        : kind === InspectorBackend.FileLocation ? fileLocationControl
                        : kind === InspectorBackend.InfoLoading ? infoLoadingControl
                        : actionControl

                    function component(componentIndex) {
                        const revision = kind === InspectorBackend.AudioCache
                            || kind === InspectorBackend.VisualCache
                            ? backend.documentRevision + backend.cacheRevision
                            : backend.revision
                        return revision >= 0 ? backend.controlComponent(
                            categoryIndex, itemIndex, index, componentIndex) : 0
                    }
                    function componentText(componentIndex) {
                        return root.refreshed(backend.controlComponentText(
                            categoryIndex, itemIndex, index, componentIndex))
                    }
                    function tooltip() {
                        const revision = kind === InspectorBackend.AudioCache
                            || kind === InspectorBackend.VisualCache
                            ? backend.documentRevision + backend.cacheRevision
                            : backend.revision
                        return revision >= 0 ? backend.controlTooltip(
                            categoryIndex, itemIndex, index) : ""
                    }
                    function minimum() {
                        return root.refreshed(backend.controlMinimum(
                            categoryIndex, itemIndex, index))
                    }
                    function maximum() {
                        return root.refreshed(backend.controlMaximum(
                            categoryIndex, itemIndex, index))
                    }
                    function dragStep() {
                        return root.refreshed(backend.controlDragStep(
                            categoryIndex, itemIndex, index))
                    }
                    function digits() {
                        return root.refreshed(backend.controlDigits(
                            categoryIndex, itemIndex, index))
                    }
                    function unit() {
                        return root.refreshed(backend.controlUnit(
                            categoryIndex, itemIndex, index))
                    }
                    function widthCharacters() {
                        return root.refreshed(backend.controlWidthCharacters(
                            categoryIndex, itemIndex, index))
                    }
                    function prefixIcon() {
                        return root.refreshed(backend.controlPrefixIcon(
                            categoryIndex, itemIndex, index))
                    }
                    function prefixIconRotates() {
                        return root.refreshed(backend.controlPrefixIconRotates(
                            categoryIndex, itemIndex, index))
                    }
                    function prefixIconRotationOffset() {
                        return root.refreshed(backend.controlPrefixIconRotationOffset(
                            categoryIndex, itemIndex, index))
                    }
                    function prefix(componentIndex) {
                        return root.refreshed(backend.controlPrefix(
                            categoryIndex, itemIndex, index, componentIndex))
                    }
                    function locked() {
                        return root.refreshed(backend.controlLock(
                            categoryIndex, itemIndex, index))
                    }
                    function edit(next) {
                        backend.setControlValue(categoryIndex, itemIndex, index, String(next))
                    }
                    function commit() {
                        backend.commitControl(categoryIndex, itemIndex, index)
                    }
                    function graphLifecycle(phase, redo) {
                        backend.controlGraphLifecycle(categoryIndex, itemIndex, index, phase, redo)
                    }
                    function moveGraphKeys(component, oldTimes, times, values) {
                        return component === 0
                            ? backend.moveControlGraphKeys(categoryIndex, itemIndex, index, oldTimes, times, values)
                            : []
                    }

                    Component {
                        id: booleanControl
                        SwitchRow {
                            label: controlLoader.label
                            subtitle: root.refreshed(backend.controlSubtitle(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            tooltip: controlLoader.tooltip()
                            active: controlLoader.value === "true"
                            onToggled: function(active) { controlLoader.edit(active) }
                        }
                    }
                    Component {
                        id: beatDetectionControl
                        SwitchRow {
                            label: controlLoader.label
                            subtitle: root.refreshed(backend.controlSubtitle(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            active: controlLoader.value === "true"
                            busy: root.refreshed(backend.controlBusy(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            onToggled: function(active) { controlLoader.edit(active) }
                        }
                    }
                    Component {
                        id: ttsEditorControl
                        TtsEditor {
                            audioId: controlLoader.value
                            documentRevision: backend.documentRevision
                            onError: function(message) { root.error(message) }
                            onOpenPath: function(url) { Qt.openUrlExternally(url) }
                        }
                    }
                    Component {
                        id: numberControl
                        ControlRow {
                            label: controlLoader.label
                            NumberPicker {
                                value: Number(controlLoader.value)
                                minimum: controlLoader.minimum()
                                maximum: controlLoader.maximum()
                                dragStep: controlLoader.dragStep()
                                digits: controlLoader.digits()
                                unitName: controlLoader.unit()
                                widthCharacters: root.refreshed(
                                    backend.controlWidthCharacters(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex,
                                        controlLoader.index))
                                onEdited: function(value) { controlLoader.edit(value) }
                                onCommitted: function(value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: fractionControl
                        ControlRow {
                            label: controlLoader.label
                            NumberPicker {
                                value: Number(controlLoader.value)
                                fractionNumerator: controlLoader.componentText(0)
                                fractionDenominator: controlLoader.componentText(1)
                                minimum: controlLoader.minimum()
                                maximum: controlLoader.maximum()
                                dragStep: controlLoader.dragStep()
                                digits: controlLoader.digits()
                                unitName: controlLoader.unit()
                                widthCharacters: root.refreshed(
                                    backend.controlWidthCharacters(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex,
                                        controlLoader.index))
                                onFractionEdited: function(numerator, denominator) {
                                    backend.setControlFraction(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                                }
                                onCommitted: function(value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: textControl
                        ControlRow {
                            label: controlLoader.label
                            SingleLineTextInput {
                                value: controlLoader.value
                                onEdited: function(value) { controlLoader.edit(value) }
                                onCommitted: function(value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: tagsControl
                        ColumnLayout {
                            ControlRow {
                                Layout.fillWidth: true
                                label: controlLoader.label
                                SingleLineTextInput {
                                    placeholderText: ComponentTranslations.text("Add tag")
                                    submitOnly: true
                                    onCommitted: value => backend.editProjectTag(value, false)
                                }
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: 4
                                Repeater {
                                    model: root.refreshed(backend.controlChoiceValues(
                                        controlLoader.categoryIndex, controlLoader.itemIndex, controlLoader.index))
                                    ToolButton {
                                        required property string modelData
                                        text: modelData + " ×"
                                        onClicked: backend.editProjectTag(modelData, true)
                                    }
                                }
                            }
                        }
                    }
                    Component {
                        id: multilineControl
                        ControlRow {
                            label: controlLoader.label
                            HoverHandler { id: multilineHover }
                            ToolTip.visible: multilineHover.hovered
                                && controlLoader.tooltip().length > 0
                            ToolTip.text: controlLoader.tooltip()
                            MultilineTextInput {
                                value: controlLoader.value
                                onEdited: function(value) { controlLoader.edit(value) }
                                onCommitted: function(value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: layeredTextControl
                        InspectorTextGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property int textRevision:
                                backend.documentRevision + backend.graphRevision
                                    + backend.playheadRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            textValue: textRevision >= 0 ? backend.controlValue(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index) : ""
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            textInterpolationLabels: backend.textInterpolationLabels()
                            textInterpolationTooltips: backend.textInterpolationTooltips()
                            textInterpolationIndexForOwner: function(ownerId) {
                                return backend.controlGraphTextInterpolation(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    ownerId)
                            }

                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceSpeedGraphComponent(
                                    0, times, segments, 0)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.setTextInterpolation(true)
                                propertyGraph.updateGraphPlayhead()
                            }

                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            onTextEdited: function(value) { controlLoader.edit(value) }
                            onTextCommitted: function(value) { controlLoader.commit() }
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.seekControlGraph(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component === 0)
                                    backend.deleteControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.addControlGraphKey(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component === 0 && backend.copyControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.pasteControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component === 0)
                                    backend.setControlGraphInterpolation(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        ownerId, interpolation)
                            }
                            onTextInterpolationChanged: function(ownerId, interpolation) {
                                backend.setControlGraphTextInterpolation(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: readOnlyControl
                        ControlRow {
                            label: controlLoader.label
                            RowLayout {
                                BusyIndicator {
                                    visible: running
                                    readonly property int busyRevision:
                                        backend.revision + backend.analysisRevision
                                    running: busyRevision >= 0 && backend.controlBusy(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex, controlLoader.index)
                                    implicitWidth: 18
                                    implicitHeight: 18
                                }
                                ReadOnlyField { text: controlLoader.value }
                            }
                        }
                    }
                    Component {
                        id: fontFamiliesControl
                        ControlRow {
                            label: controlLoader.label
                            FontFamilyList {
                                value: controlLoader.value
                                browserBackend: backend
                                categoryIndex: controlLoader.categoryIndex
                                itemIndex: controlLoader.itemIndex
                                controlIndex: controlLoader.index
                                onEdited: function(value) { controlLoader.edit(value) }
                            }
                        }
                    }
                    Component {
                        id: infoHeadingControl
                        Label {
                            text: controlLoader.label
                            font.bold: true
                            Layout.fillWidth: true
                            Layout.topMargin: 8
                            wrapMode: Text.Wrap
                        }
                    }
                    Component {
                        id: infoArtworkControl
                        ColumnLayout {
                            spacing: 6
                            Label {
                                text: controlLoader.label
                                font.bold: true
                                Layout.fillWidth: true
                            }
                            Image {
                                source: controlLoader.value
                                asynchronous: true
                                cache: true
                                fillMode: Image.PreserveAspectFit
                                sourceSize.height: 220
                                Layout.fillWidth: true
                                Layout.preferredHeight: 220
                            }
                        }
                    }
                    Component {
                        id: fileLocationControl
                        ControlRow {
                            label: controlLoader.label
                            RowLayout {
                                spacing: 6
                                ReadOnlyField {
                                    text: controlLoader.value
                                    Layout.fillWidth: true
                                }
                                ToolButton {
                                    icon.source: "qrc:/shrimply/icons/folder-open-symbolic.svg"
                                    ToolTip.visible: hovered
                                    ToolTip.text: controlLoader.tooltip()
                                    onClicked: backend.showControlPath(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex,
                                        controlLoader.index)
                                }
                            }
                        }
                    }
                    Component {
                        id: infoLoadingControl
                        ControlRow {
                            label: controlLoader.label
                            RowLayout {
                                spacing: 6
                                BusyIndicator {
                                    running: true
                                    implicitWidth: 18
                                    implicitHeight: 18
                                }
                                Label { text: controlLoader.value }
                            }
                        }
                    }
                    Component {
                        id: colorControl
                        ControlRow {
                            label: controlLoader.label
                            ColorPicker {
                                title: controlLoader.tooltip().length > 0
                                    ? controlLoader.tooltip() : controlLoader.label
                                color: Qt.rgba(
                                    controlLoader.component(0) / 255,
                                    controlLoader.component(1) / 255,
                                    controlLoader.component(2) / 255,
                                    controlLoader.component(3) / 255)
                                withAlpha: root.refreshed(backend.controlWithAlpha(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex,
                                    controlLoader.index))
                                onSelected: function(color) {
                                    backend.setControlColor(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex,
                                        controlLoader.index,
                                        color.r, color.g, color.b, color.a)
                                }
                                onScreenColorFailed: function(message) { root.error(message) }
                            }
                        }
                    }
                    Component {
                        id: layeredColorControl
                        InspectorGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property int colorRevision:
                                backend.documentRevision + backend.graphRevision
                                    + backend.playheadRevision
                            readonly property var colorChannels: {
                                const revision = propertyGraph.colorRevision
                                return revision >= 0 ? backend.controlColor(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index) : []
                            }
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            graphValueDrivesEditor: false
                            initialGraphValue: 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()

                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceSpeedGraphComponent(
                                    0, times, segments, 0)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }

                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()

                            RowLayout {
                                ColorPicker {
                                    color: propertyGraph.colorChannels.length === 4 ? Qt.rgba(
                                        Number(propertyGraph.colorChannels[0]) / 255,
                                        Number(propertyGraph.colorChannels[1]) / 255,
                                        Number(propertyGraph.colorChannels[2]) / 255,
                                        Number(propertyGraph.colorChannels[3]) / 255) : "transparent"
                                    title: controlLoader.label
                                    withAlpha: root.refreshed(backend.controlWithAlpha(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index))
                                    Layout.fillWidth: true
                                    onSelected: function(color) {
                                        backend.setControlColor(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex, controlLoader.index,
                                            color.r, color.g, color.b, color.a)
                                        controlLoader.commit()
                                    }
                                    onScreenColorFailed: function(message) { root.error(message) }
                                }
                                ToolButton {
                                    visible: root.refreshed(backend.controlHasAction(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index))
                                    enabled: root.refreshed(backend.controlActionSensitive(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index))
                                    flat: true
                                    icon.source: root.iconUrl(controlLoader.prefixIcon())
                                    display: AbstractButton.IconOnly
                                    ToolTip.visible: hovered && controlLoader.tooltip().length > 0
                                    ToolTip.text: controlLoader.tooltip()
                                    onClicked: backend.triggerControlAction(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                }
                            }

                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.seekControlGraph(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component === 0)
                                    backend.deleteControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.addControlGraphKey(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component === 0 && backend.copyControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.pasteControlGraphKeys(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component === 0)
                                    backend.setControlGraphInterpolation(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: selectorControl
                        ControlRow {
                            id: selectorRow
                            readonly property var values: root.refreshed(
                                backend.controlChoiceValues(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex,
                                    controlLoader.index))
                            readonly property var labels: root.refreshed(
                                backend.controlChoiceLabels(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex,
                                    controlLoader.index))
                            readonly property var icons: root.refreshed(
                                backend.controlChoiceIcons(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex,
                                    controlLoader.index))
                            label: controlLoader.label
                            HoverHandler { id: selectorHover }
                            ToolTip.visible: selectorHover.hovered
                                && controlLoader.tooltip().length > 0
                            ToolTip.text: controlLoader.tooltip()
                            RowLayout {
                                spacing: 6
                                Loader {
                                    Layout.fillWidth: true
                                    sourceComponent: selectorRow.icons.length > 0
                                        ? buttonSelector : dropdownSelector
                                }
                                BusyIndicator {
                                    visible: running
                                    running: backend.controlBusy(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex,
                                        controlLoader.index)
                                    implicitWidth: 18
                                    implicitHeight: 18
                                }
                            }
                            Component {
                                id: dropdownSelector
                                Dropdown {
                                    enabled: controlLoader.editable && controlLoader.sensitive
                                    value: controlLoader.value
                                    values: selectorRow.values
                                    labels: selectorRow.labels
                                    onSelected: function(value) {
                                        controlLoader.edit(value)
                                        controlLoader.commit()
                                    }
                                }
                            }
                            Component {
                                id: buttonSelector
                                ButtonSelector {
                                    enabled: controlLoader.editable && controlLoader.sensitive
                                    value: controlLoader.value
                                    values: selectorRow.values
                                    labels: selectorRow.labels
                                    icons: selectorRow.icons
                                    onSelected: function(value) {
                                        controlLoader.edit(value)
                                        controlLoader.commit()
                                    }
                                }
                            }
                        }
                    }
                    Component {
                        id: vector2Control
                        ControlRow {
                            label: controlLoader.label
                            Number2Picker {
                                first: controlLoader.component(0)
                                second: controlLoader.component(1)
                                minimum: controlLoader.minimum()
                                maximum: controlLoader.maximum()
                                dragStep: controlLoader.dragStep()
                                digits: controlLoader.digits()
                                unitName: controlLoader.unit()
                                firstPrefix: controlLoader.prefix(0)
                                secondPrefix: controlLoader.prefix(1)
                                enableLock: controlLoader.locked()
                                onValuesEdited: function(first, second, component) {
                                    backend.setControlComponents(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        first, second, 0, component)
                                }
                                onFirstCommitted: function(value) { controlLoader.commit() }
                                onSecondCommitted: function(value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: vector3Control
                        ControlRow {
                            label: controlLoader.label
                            Number3Picker {
                                first: controlLoader.component(0)
                                second: controlLoader.component(1)
                                third: controlLoader.component(2)
                                minimum: controlLoader.minimum()
                                maximum: controlLoader.maximum()
                                dragStep: controlLoader.dragStep()
                                digits: controlLoader.digits()
                                unitName: controlLoader.unit()
                                prefixes: [
                                    controlLoader.prefix(0),
                                    controlLoader.prefix(1),
                                    controlLoader.prefix(2)
                                ]
                                enableLock: controlLoader.locked()
                                onValuesEdited: function(first, second, third, component) {
                                    backend.setControlComponents(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        first, second, third, component)
                                }
                                onCommitted: function(axis, value) { controlLoader.commit() }
                            }
                        }
                    }
                    Component {
                        id: layeredNumberControl
                        InspectorGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property int graphTransformRevision:
                                controlLoader.transformLive ? backend.transformRevision : 0
                            readonly property int scalarValueRevision:
                                backend.documentRevision + backend.playheadRevision
                                    + backend.graphRevision + graphTransformRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision
                                        + propertyGraph.graphTransformRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            initialGraphValue: scalarValueRevision >= 0
                                ? Number(backend.controlValue(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)) : 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            readonly property int automatic: root.refreshed(backend.controlAuto(
                                controlLoader.categoryIndex, controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const values = backend.controlGraphPointValues(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceRawGraphComponent(
                                    0, times, values, segments, Number(controlLoader.value))
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphTransformRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            RowLayout {
                                spacing: 4
                                ToolButton {
                                    visible: propertyGraph.automatic >= 0
                                    checkable: true
                                    checked: propertyGraph.automatic === 1
                                    text: ComponentTranslations.text("Auto")
                                    display: AbstractButton.IconOnly
                                    icon.source: root.iconUrl(checked ? "changes-allow-symbolic" : "changes-prevent-symbolic")
                                    ToolTip.visible: hovered
                                    ToolTip.text: text
                                    onClicked: backend.setControlAuto(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, checked)
                                }
                                NumberPicker {
                                    Layout.fillWidth: true
                                    value: propertyGraph.graphValue
                                    minimum: controlLoader.minimum()
                                    maximum: controlLoader.maximum()
                                    dragStep: controlLoader.dragStep()
                                    digits: controlLoader.digits()
                                    unitName: controlLoader.unit()
                                    widthCharacters: controlLoader.widthCharacters()
                                    prefixIconSource: root.iconUrl(controlLoader.prefixIcon())
                                    prefixIconRotates: controlLoader.prefixIconRotates()
                                    prefixIconRotationOffsetDegrees:
                                        controlLoader.prefixIconRotationOffset()
                                    onEdited: function(value) { propertyGraph.editValue(value) }
                                    onCommitted: function(value) { controlLoader.commit() }
                                }
                            }
                            onBaseValueEdited: function(value) { controlLoader.edit(value) }
                            onKeyframeValueEdited: function(value) { controlLoader.edit(value) }
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.seekControlGraph(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component !== 0)
                                    return
                                backend.deleteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.addControlGraphKey(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component !== 0)
                                    return
                                if (backend.copyControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.pasteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component !== 0)
                                    return
                                backend.setControlGraphInterpolation(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: layeredDrawingControl
                        InspectorGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision: backend.playheadRevision
                            readonly property var expressionResult: {
                                const revision = backend.documentRevision
                                    + backend.expressionRevision + backend.playheadRevision
                                return propertyGraph.expression && revision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index) : []
                            }
                            label: controlLoader.label
                            initialGraphValue: 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()

                            Label {
                                text: controlLoader.value
                                color: palette.placeholderText
                                Layout.fillWidth: true
                            }

                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceSpeedGraphComponent(0, times, segments, 0)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.seekControlGraph(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component === 0)
                                    backend.deleteControlGraphKeys(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.addControlGraphKey(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component === 0 && backend.copyControlGraphKeys(
                                        controlLoader.categoryIndex, controlLoader.itemIndex,
                                        controlLoader.index, times))
                                    propertyGraph.copyExternalClipboardMarker()
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component === 0)
                                    backend.pasteControlGraphKeys(controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index,
                                        numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component === 0)
                                    backend.setControlGraphInterpolation(
                                        controlLoader.categoryIndex, controlLoader.itemIndex,
                                        controlLoader.index, ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: layeredBooleanControl
                        InspectorGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            initialGraphValue: controlLoader.value === "true" ? 1 : 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const values = backend.controlGraphPointValues(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceStepGraphComponent(0, times, values)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            SwitchRow {
                                label: ""
                                active: propertyGraph.graphValue >= 0.5
                                onToggled: function(active) {
                                    propertyGraph.editValue(active ? 1 : 0)
                                    controlLoader.commit()
                                }
                            }
                            onBaseValueEdited: function(value) {
                                controlLoader.edit(value >= 0.5)
                            }
                            onKeyframeValueEdited: function(value) {
                                controlLoader.edit(value >= 0.5)
                            }
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.seekControlGraph(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component !== 0)
                                    return
                                backend.deleteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.addControlGraphKey(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component !== 0)
                                    return
                                if (backend.copyControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.pasteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: layeredSelectorControl
                        InspectorGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            readonly property var values: root.refreshed(
                                backend.controlChoiceValues(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            readonly property int selectedIndex: Math.max(0,
                                values.indexOf(controlLoader.value))
                            label: controlLoader.label
                            initialGraphValue: selectedIndex
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const pointValues = backend.controlGraphPointValues(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceStepGraphComponent(0, times, pointValues)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            Dropdown {
                                value: propertyGraph.values[Math.max(0, Math.min(
                                    propertyGraph.values.length - 1,
                                    Math.round(propertyGraph.graphValue)))] || ""
                                values: propertyGraph.values
                                labels: root.refreshed(backend.controlChoiceLabels(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                                onSelected: function(value) {
                                    propertyGraph.editValue(propertyGraph.values.indexOf(value))
                                    controlLoader.commit()
                                }
                            }
                            onBaseValueEdited: function(value) {
                                const index = Math.max(0, Math.min(values.length - 1,
                                    Math.round(value)))
                                if (values.length > 0)
                                    controlLoader.edit(values[index])
                            }
                            onKeyframeValueEdited: function(value) {
                                const index = Math.max(0, Math.min(values.length - 1,
                                    Math.round(value)))
                                if (values.length > 0)
                                    controlLoader.edit(values[index])
                            }
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.seekControlGraph(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component !== 0)
                                    return
                                backend.deleteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.addControlGraphKey(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component !== 0)
                                    return
                                if (backend.copyControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.pasteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: layeredVector2Control
                        InspectorPairGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property int graphTransformRevision:
                                controlLoader.transformLive ? backend.transformRevision : 0
                            readonly property int pairValueRevision:
                                backend.documentRevision + backend.playheadRevision
                                    + backend.graphRevision + graphTransformRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision
                                        + propertyGraph.graphTransformRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            graphValueDrivesEditor: false
                            initialGraphValue: pairValueRevision >= 0
                                ? backend.controlComponent(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, 0) : 0
                            initialSecondValue: pairValueRevision >= 0
                                ? backend.controlComponent(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, 1) : 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            minimum: controlLoader.minimum()
                            maximum: controlLoader.maximum()
                            dragStep: controlLoader.dragStep()
                            digits: controlLoader.digits()
                            widthCharacters: controlLoader.widthCharacters()
                            unitName: controlLoader.unit()
                            firstPrefix: controlLoader.prefix(0)
                            secondPrefix: controlLoader.prefix(1)
                            enableLock: controlLoader.locked()
                            trailing: Loader {
                                active: controlLoader.inlineRowPrimary
                                sourceComponent: RowLayout {
                                    id: inlineControlRow
                                    readonly property int selectorIndex:
                                        backend.controlRowMember(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            controlLoader.index,
                                            InspectorBackend.Auxiliary)
                                    readonly property int removeIndex:
                                        backend.controlRowMember(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            controlLoader.index,
                                            InspectorBackend.TrailingAction)
                                    Dropdown {
                                        Layout.fillWidth: true
                                        visible: inlineControlRow.selectorIndex >= 0
                                        enabled: backend.controlEditable(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.selectorIndex)
                                            && backend.controlSensitive(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                inlineControlRow.selectorIndex)
                                        value: root.refreshed(backend.controlValue(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.selectorIndex))
                                        values: root.refreshed(backend.controlChoiceValues(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.selectorIndex))
                                        labels: root.refreshed(backend.controlChoiceLabels(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.selectorIndex))
                                        ToolTip.visible: hovered
                                        ToolTip.text: backend.controlLabel(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.selectorIndex)
                                        onSelected: function(value) {
                                            backend.setControlValue(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                inlineControlRow.selectorIndex,
                                                String(value))
                                            backend.commitControl(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                inlineControlRow.selectorIndex)
                                        }
                                    }
                                    ToolButton {
                                        flat: true
                                        enabled: backend.controlSensitive(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.removeIndex)
                                        icon.source: root.iconUrl(backend.controlPrefixIcon(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.removeIndex))
                                        display: AbstractButton.IconOnly
                                        ToolTip.visible: hovered
                                        ToolTip.text: backend.controlTooltip(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.removeIndex)
                                        onClicked: backend.triggerControlAction(
                                            controlLoader.categoryIndex,
                                            controlLoader.itemIndex,
                                            inlineControlRow.removeIndex)
                                    }
                                }
                            }
                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceSpeedGraphComponent(
                                    0, times, segments, 0)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphTransformRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            onBasePairEdited: function(first, second) {
                                backend.setControlComponents(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    first, second, 0, 0)
                            }
                            onKeyframePairEdited: function(first, second, component) {
                                backend.setControlComponents(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    first, second, 0, component)
                            }
                            onPairCommitted: controlLoader.commit()
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.seekControlGraph(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component !== 0)
                                    return
                                backend.deleteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.addControlGraphKey(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component !== 0)
                                    return
                                if (backend.copyControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.pasteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component !== 0)
                                    return
                                backend.setControlGraphInterpolation(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: mediaFileControl
                        ItemDelegate {
                            id: mediaFile
                            readonly property string source: root.refreshed(backend.controlTooltip(0, 0, controlLoader.index))
                            readonly property string mediaIcon: root.refreshed(backend.controlPrefixIcon(0, 0, controlLoader.index))
                            readonly property string dragPayload: root.refreshed(
                                backend.controlDragPayload(0, 0, controlLoader.index))
                            property string activeDragPayload: ""

                            function select(modifiers) {
                                if (mediaIcon.length > 0)
                                    backend.mediaBinSelect(controlLoader.index, fileSearch.text,
                                        !!(modifiers & Qt.ShiftModifier), !!(modifiers & (Qt.ControlModifier | Qt.MetaModifier)))
                            }

                            Drag.active: fileDrag.active && activeDragPayload.length > 0
                            Drag.dragType: Drag.Automatic
                            Drag.supportedActions: Qt.CopyAction
                            Drag.mimeData: ({ "application/x-shrimply-project-file": activeDragPayload })
                            DragHandler {
                                id: fileDrag
                                enabled: mediaFile.dragPayload.length > 0
                                target: null
                                onActiveChanged: mediaFile.activeDragPayload = active
                                    ? backend.mediaBinDragPayload(controlLoader.index, fileSearch.text) : ""
                            }
                            MouseArea {
                                anchors.fill: parent
                                enabled: mediaFile.mediaIcon.length > 0
                                acceptedButtons: Qt.LeftButton | Qt.RightButton
                                onClicked: function(mouse) {
                                    if (mouse.button === Qt.RightButton) {
                                        fileRowMenu.showAt(controlLoader.index, mediaFile, Qt.point(mouse.x, mouse.y))
                                    } else {
                                        mediaFile.forceActiveFocus(Qt.MouseFocusReason)
                                        mediaFile.select(mouse.modifiers)
                                    }
                                }
                            }
                            readonly property var access: root.refreshed(backend.mediaBinAccess(controlLoader.index))
                            highlighted: root.refreshed(backend.mediaBinSelected(controlLoader.index))
                            Accessible.selectable: mediaIcon.length > 0
                            Accessible.selected: highlighted
                            ToolTip.visible: hovered && source.length > 0
                            ToolTip.text: source
                            onClicked: select(Qt.NoModifier)
                            contentItem: RowLayout {
                                spacing: 8
                                Image {
                                    visible: mediaFile.mediaIcon.length > 0
                                    Layout.preferredWidth: 16
                                    Layout.preferredHeight: 16
                                    source: root.iconUrl(mediaFile.mediaIcon)
                                }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0
                                    Label {
                                        text: controlLoader.label
                                        Layout.fillWidth: true
                                        elide: Text.ElideMiddle
                                    }
                                    Label {
                                        visible: text.length > 0
                                        text: controlLoader.value
                                        Layout.fillWidth: true
                                    }
                                }
                                Image {
                                    visible: !!mediaFile.access.icon
                                    Layout.preferredWidth: 16
                                    Layout.preferredHeight: 16
                                    source: root.iconUrl(mediaFile.access.icon || "")
                                    Accessible.name: mediaFile.access.label || ""
                                    ToolTip.visible: accessHover.hovered
                                    ToolTip.text: Accessible.name
                                    HoverHandler { id: accessHover }
                                }
                            }
                        }
                    }
                    Component {
                        id: actionControl
                        Loader {
                            id: actionLoader
                            Layout.fillWidth: true
                            readonly property var presentation: root.refreshed(backend.controlActionPresentation(
                                controlLoader.categoryIndex, controlLoader.itemIndex, controlLoader.index))
                            readonly property string dragPayload: root.refreshed(backend.controlDragPayload(
                                controlLoader.categoryIndex, controlLoader.itemIndex, controlLoader.index))
                            readonly property bool iconOnlyRow:
                                controlLoader.label.length > 0
                                && presentation.iconOnly
                                && !!presentation.icon
                                && dragPayload.length === 0
                            sourceComponent: iconOnlyRow ? labeledIconAction
                                : controlLoader.label.length === 0
                                    && !!presentation.icon
                                    && dragPayload.length === 0
                                ? flatActionButton : labeledActionButton
                            Component {
                                id: flatActionButton
                                ProgressButton {
                                    text: actionLoader.presentation.label || ""
                                    enabled: actionLoader.presentation.enabled === true
                                    flat: true
                                    icon.source: root.iconUrl(actionLoader.presentation.icon || "")
                                    ToolTip.visible: hovered && !!actionLoader.presentation.tooltip
                                    ToolTip.text: actionLoader.presentation.tooltip || ""
                                    onClicked: backend.triggerControlAction(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                }
                            }
                            Component {
                                id: labeledIconAction
                                ControlRow {
                                    label: controlLoader.label
                                    RowLayout {
                                        Item { Layout.fillWidth: true }
                                        ToolButton {
                                            flat: true
                                            enabled: actionLoader.presentation.enabled === true
                                            icon.source: root.iconUrl(actionLoader.presentation.icon || "")
                                            display: AbstractButton.IconOnly
                                            Accessible.name: actionLoader.presentation.label || controlLoader.label
                                            ToolTip.visible: hovered && !!actionLoader.presentation.tooltip
                                            ToolTip.text: actionLoader.presentation.tooltip || ""
                                            onClicked: backend.triggerControlAction(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                controlLoader.index)
                                        }
                                    }
                                }
                            }
                            Component {
                                id: labeledActionButton
                                ControlRow {
                                    label: controlLoader.label === actionLoader.presentation.label
                                        ? "" : controlLoader.label
                                    subtitle: root.refreshed(backend.controlSubtitle(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index))
                                    RowLayout {
                                        Layout.fillWidth: true
                                        ProgressButton {
                                            id: actionButton
                                            text: actionLoader.presentation.label || ""
                                            enabled: actionLoader.presentation.enabled === true
                                            icon.source: root.iconUrl(actionLoader.presentation.icon || "")
                                            progressState: backend.controlBusy(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                controlLoader.index)
                                                    ? ProgressButton.Indeterminate
                                                    : ProgressButton.Idle
                                            Layout.fillWidth: true
                                            Drag.active: actionDrag.active
                                            Drag.dragType: Drag.Automatic
                                            Drag.supportedActions: Qt.CopyAction
                                            Drag.mimeData: ({ "application/x-shrimply-mask-modifier": actionLoader.dragPayload })
                                            DragHandler {
                                                id: actionDrag
                                                enabled: actionLoader.dragPayload.length > 0
                                                target: null
                                            }
                                            ToolTip.visible: hovered && !!actionLoader.presentation.tooltip
                                            ToolTip.text: actionLoader.presentation.tooltip || ""
                                            onClicked: {
                                                if (actionLoader.dragPayload.length === 0)
                                                    backend.triggerControlAction(
                                                        controlLoader.categoryIndex,
                                                        controlLoader.itemIndex,
                                                        controlLoader.index)
                                            }
                                        }
                                        ToolButton {
                                            readonly property string actionIcon:
                                                backend.controlActionIcon(
                                                    controlLoader.categoryIndex,
                                                    controlLoader.itemIndex,
                                                    controlLoader.index)
                                            visible: backend.controlHasAction(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                controlLoader.index)
                                                && actionIcon.length > 0
                                            flat: true
                                            icon.source: root.iconUrl(actionIcon)
                                            display: AbstractButton.IconOnly
                                            ToolTip.visible: hovered
                                            ToolTip.text: backend.controlActionTooltip(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                controlLoader.index)
                                            onClicked: backend.triggerSecondaryControlAction(
                                                controlLoader.categoryIndex,
                                                controlLoader.itemIndex,
                                                controlLoader.index)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Component {
                        id: progressControl
                        RowLayout {
                            SystemPalette { id: progressPalette }
                            Layout.fillWidth: true
                            Item { Layout.fillWidth: true }
                            ProgressButton {
                                id: progressButton
                                readonly property var presentation: {
                                    const revision = backend.documentRevision
                                        + backend.cacheRevision + backend.analysisRevision
                                    return revision >= 0 ? backend.controlProgressButton(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index, hovered) : ({})
                                }
                                enabled: presentation.sensitive === true
                                highlighted: presentation.suggested === true
                                text: presentation.label || ""
                                progressState: presentation.active !== true ? ProgressButton.Idle
                                    : presentation.progress < 0 ? ProgressButton.Indeterminate
                                    : ProgressButton.Progress
                                progress: presentation.active === true ? presentation.progress : 0
                                palette.button: presentation.destructive === true
                                    ? backend.destructiveBackground() : progressPalette.button
                                palette.buttonText: presentation.destructive === true
                                    ? backend.destructiveForeground() : progressPalette.buttonText
                                ToolTip.visible: hovered && (presentation.tooltip || "").length > 0
                                ToolTip.text: presentation.tooltip || ""
                                onClicked: backend.triggerControlAction(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                Timer {
                                    interval: 50
                                    repeat: true
                                    running: controlLoader.kind === InspectorBackend.Analysis
                                        && progressButton.presentation.active === true
                                    onTriggered: backend.pollAnalysisControl(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                }
                            }
                        }
                    }
                    Component {
                        id: audioModifierMenuControl
                        RowLayout {
                            id: modifierMenuRow
                            readonly property var presentation: root.refreshed(
                                backend.controlModifierMenu(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            Layout.fillWidth: true
                            Item { Layout.fillWidth: true }
                            ModifierMenuButton {
                                text: ComponentTranslations.text(controlLoader.label)
                                searchPlaceholderText: controlLoader.tooltip()
                                values: modifierMenuRow.presentation.values
                                labels: modifierMenuRow.presentation.labels
                                searchTerms: modifierMenuRow.presentation.searchTerms
                                onSelected: function(value) { controlLoader.edit(value) }
                            }
                            Button {
                                visible: modifierMenuRow.presentation.pasteVisible
                                flat: true
                                icon.source: "qrc:/shrimply/icons/edit-paste-symbolic.svg"
                                text: modifierMenuRow.presentation.pasteLabel
                                display: AbstractButton.IconOnly
                                ToolTip.visible: hovered
                                ToolTip.text: text
                                onClicked: controlLoader.edit("__paste__")
                            }
                            Item { Layout.fillWidth: true }
                        }
                    }
                    Component {
                        id: layeredVector3Control
                        InspectorTripleGraphProperty {
                            id: propertyGraph
                            expressionDiagnosticProvider: function(source) {
                                return root.expressionDiagnostic(source)
                            }
                            expressionDiagnosticDebounce: root.expressionDiagnosticDebounce
                            expressionNames: backend.expressionNames(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            expressionCopilotKind: backend.expressionCopilotKind(controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index)
                            readonly property int graphDocumentRevision: backend.documentRevision
                            readonly property int graphModelRevision: backend.graphRevision
                            readonly property int graphPlayheadRevision:
                                backend.playheadRevision
                            readonly property int tripleValueRevision:
                                backend.documentRevision + backend.playheadRevision
                                    + backend.graphRevision
                            readonly property var expressionResult: {
                                const documentRevision = backend.documentRevision
                                const expressionRevision = backend.expressionRevision
                                const playheadRevision = backend.playheadRevision
                                return propertyGraph.expression
                                        && documentRevision + expressionRevision
                                        + playheadRevision >= 0
                                    ? backend.controlExpressionResult(
                                        controlLoader.categoryIndex,
                                        controlLoader.itemIndex, controlLoader.index)
                                    : []
                            }
                            label: controlLoader.label
                            graphValueDrivesEditor: false
                            initialGraphValue: tripleValueRevision >= 0
                                ? backend.controlComponent(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, 0) : 0
                            initialSecondValue: tripleValueRevision >= 0
                                ? backend.controlComponent(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, 1) : 0
                            initialThirdValue: tripleValueRevision >= 0
                                ? backend.controlComponent(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, 2) : 0
                            keyframes: root.refreshed(backend.controlKeyframes(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expression: root.refreshed(backend.controlExpression(
                                controlLoader.categoryIndex,
                                controlLoader.itemIndex, controlLoader.index))
                            expressionValue: root.refreshed(
                                backend.controlExpressionSource(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index))
                            expressionOutput: expressionResult.length > 0
                                ? expressionResult[0] : ""
                            expressionError: expressionResult.length > 1
                                ? expressionResult[1] : ""
                            externalClipboardMarker: backend.keyframeClipboardMarker()
                            minimum: controlLoader.minimum()
                            maximum: controlLoader.maximum()
                            dragStep: controlLoader.dragStep()
                            digits: controlLoader.digits()
                            widthCharacters: controlLoader.widthCharacters()
                            unitName: controlLoader.unit()
                            prefixes: [controlLoader.prefix(0), controlLoader.prefix(1),
                                controlLoader.prefix(2)]
                            enableLock: controlLoader.locked()
                            function updateGraphPlayhead() {
                                if (!propertyGraph.keyframes)
                                    return
                                const playhead = backend.controlGraphPlayhead(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (playhead.length === 2)
                                    propertyGraph.setGraphPlayhead(playhead[0], playhead[1])
                            }
                            function configureGraph() {
                                if (!propertyGraph.keyframes)
                                    return
                                const times = backend.controlGraphPointTimes(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const segments = backend.controlGraphSegments(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                const timing = backend.controlGraphTiming(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index)
                                if (timing.length !== 6)
                                    return
                                propertyGraph.replaceSpeedGraphComponent(
                                    0, times, segments, 0)
                                propertyGraph.setGraphRange(
                                    timing[0], timing[1], timing[2], timing[3])
                                propertyGraph.setGraphFrameStep(timing[4], timing[5])
                                propertyGraph.setGraphSnapping(
                                    backend.keyframeSnappingEnabled(),
                                    backend.keyframeSnappingRadius())
                                propertyGraph.setGraphExternalClipboard(true)
                                propertyGraph.updateGraphPlayhead()
                            }
                            Component.onCompleted: configureGraph()
                            onGraphLoaded: configureGraph()
                            onGraphDocumentRevisionChanged: configureGraph()
                            onGraphModelRevisionChanged: configureGraph()
                            onGraphPlayheadRevisionChanged: updateGraphPlayhead()
                            onBaseTripleEdited: function(first, second, third) {
                                backend.setControlComponents(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    first, second, third, 0)
                            }
                            onKeyframeTripleEdited: function(first, second, third, component) {
                                backend.setControlComponents(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    first, second, third, component)
                            }
                            onTripleCommitted: controlLoader.commit()
                            onGraphPlaybackToggled: backend.toggleControlGraphPlayback()
                            onGraphPlayheadChanged: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.seekControlGraph(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            graphMoveHandler: controlLoader.moveGraphKeys
                            graphLifecycleHandler: controlLoader.graphLifecycle
                            onGraphKeysDeleted: function(component, times) {
                                if (component !== 0)
                                    return
                                backend.deleteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)
                            }
                            onGraphKeyAdded: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.addControlGraphKey(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphCopyRequested: function(component, times) {
                                if (component !== 0)
                                    return
                                if (backend.copyControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, times)) {
                                    propertyGraph.copyExternalClipboardMarker()
                                }
                            }
                            onGraphPasteRequested: function(component, numerator, denominator) {
                                if (component !== 0)
                                    return
                                backend.pasteControlGraphKeys(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    numerator, denominator)
                            }
                            onGraphInterpolationChanged: function(component, ownerId, interpolation) {
                                if (component !== 0)
                                    return
                                backend.setControlGraphInterpolation(
                                    controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index,
                                    ownerId, interpolation)
                            }
                            onKeyframesToggled: function(enabled) {
                                backend.setControlKeyframes(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionToggled: function(enabled) {
                                backend.setControlExpression(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, enabled)
                            }
                            onExpressionEdited: function(value) {
                                backend.setControlExpressionSource(controlLoader.categoryIndex,
                                    controlLoader.itemIndex, controlLoader.index, value)
                            }
                            onExpressionCommitted: controlLoader.commit()
                        }
                    }
                    Component {
                        id: projectSettingsControl
                        ProjectSettingsSelector {
                            backend: projectSettingsDraft
                            initialWidth: controlLoader.component(0)
                            initialHeight: controlLoader.component(1)
                            initialFpsNumerator: controlLoader.componentText(2)
                            initialFpsDenominator: controlLoader.componentText(3)
                            onApplyRequested: function(width, height, numerator, denominator) {
                                backend.applyProjectSettings(width, height, numerator, denominator)
                            }
                        }
                    }
                    Component {
                        id: performanceControl
                        LivePerformance { Layout.fillWidth: true }
                    }
                }
            }
        }
    }
}
