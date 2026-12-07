import QtQuick
import QtQuick.Controls
import QtTest

Item {
    id: fixture
    width: 200
    height: 100
    property bool alternateAccent: false

    ToolBar {
        id: toolbar
        width: 200
        height: 100
        Binding on palette.accent {
            when: fixture.alternateAccent
            value: Application.styleHints.colorScheme === Qt.Dark ? "#89bbff" : "#3e125f"
        }
        Row {
            anchors.centerIn: parent
            spacing: 8
            ActivityIndicator {
                id: status
                iconSource: "check-plain-symbolic.svg"
                foreground: toolbar.palette.windowText
            }
            ToolButton {
                icon.source: "ruler-angled-symbolic.svg"
            }
            ToolButton {
                id: ocr
                property bool recognizing: false
                checkable: true
                checked: true
                text: "Text Selection"
                icon.source: "scanner-symbolic.svg"
                display: AbstractButton.IconOnly
                Binding {
                    target: ocr.contentItem
                    property: "opacity"
                    value: 0
                    when: ocr.recognizing
                }
                ActivityIndicator {
                    id: scanner
                    anchors.centerIn: ocr.contentItem
                    foreground: ocr.contentItem?.color ?? ocr.palette.buttonText
                    busy: ocr.recognizing
                    visible: busy
                }
            }
        }
    }

    TestCase {
    name: "FluentPreview"
    when: windowShown

    function test_palette_data() {
        return [ { tag: "system", alternateAccent: false }, { tag: "custom", alternateAccent: true } ]
    }

    function test_palette(data) {
        fixture.alternateAccent = data.alternateAccent
        wait(150)
        verify(ocr.visible)
        verify(ocr.width > 16)
        const baseline = grabImage(toolbar)
        status.busy = true
        ocr.recognizing = true
        const ring = scanner.children[1]
        compare(ring.width, 16)
        compare(ring.height, 16)
        compare(ring.palette.accent, ocr.contentItem.color)
        compare(ocr.contentItem.opacity, 0)
        compare(status.children[1].palette.accent, toolbar.palette.windowText)
        verify(String(ring.contentItem.ring).includes("QQuickShape"), "Expected FluentWinUI3 ring")
        console.log("Qt scheme", data.tag, "accent", ocr.palette.accent, "foreground", ring.palette.accent)
        wait(420)
        const busy = grabImage(toolbar)
        compare(ring.visible, true)
        compare(ring.contentItem.ring.width, 16)
        verify(!busy.equals(baseline), "Spinner did not replace scanner")
        let painted = false
        const point = ocr.mapToItem(toolbar, ocr.width / 2, ocr.height / 2)
        const centerX = Math.floor(point.x)
        const centerY = Math.floor(point.y)
        const center = busy.pixel(centerX, centerY)
        for (let y = centerY - 7; y <= centerY + 7; ++y) {
            for (let x = centerX - 7; x <= centerX + 7; ++x) {
                const pixel = busy.pixel(x, y)
                painted = painted || Math.max(Math.abs(pixel.r-center.r), Math.abs(pixel.g-center.g), Math.abs(pixel.b-center.b)) > 0.1
            }
        }
        verify(painted, "Spinner blended into the checked background")
        wait(150)
        verify(!grabImage(toolbar).equals(busy), "Spinner did not animate")
        grabImage(toolbar).save("fluent-" + data.tag + ".png")
        status.busy = false
        ocr.recognizing = false
        tryCompare(ocr.contentItem, "opacity", 1)
        tryVerify(() => grabImage(toolbar).equals(baseline))
    }
}
}
