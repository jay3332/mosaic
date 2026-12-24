import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Todo

ApplicationWindow {
    id: window

    function add() {
        items.add(draft.text)
        if (draft.text.trim())
            draft.clear()
    }

    width: 800
    height: 600
    visible: true
    title: qsTr("To do")

    Items { id: items }
    ShownItems { id: shown; sourceModel: items }

    ColumnLayout {
        anchors {
            top: parent.top
            bottom: parent.bottom
            horizontalCenter: parent.horizontalCenter
            margins: 16
        }
        width: Math.min(parent.width - 32, 520)
        spacing: 12

        Label {
            text: qsTr("To do")
            font.pixelSize: 32
        }
        RowLayout {
            spacing: 8

            TextField {
                id: draft
                placeholderText: qsTr("What needs doing?")
                Layout.fillWidth: true
                onAccepted: window.add()
            }
            Button {
                text: qsTr("Add")
                enabled: draft.text.trim() !== ""
                onClicked: window.add()
            }
        }
        RowLayout {
            spacing: 8

            Repeater {
                model: [
                    { text: qsTr("All"), filter: ShownItems.All },
                    { text: qsTr("Open"), filter: ShownItems.Open },
                    { text: qsTr("Done"), filter: ShownItems.Done }
                ]
                Button {
                    required property var modelData

                    text: modelData.text
                    checkable: true
                    autoExclusive: true
                    checked: shown.filter === modelData.filter
                    onClicked: shown.filter = modelData.filter
                }
            }
        }
        Label { text: qsTr("%1 left").arg(items.open) }

        ListView {
            id: list
            model: shown
            clip: true
            visible: count > 0
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.maximumHeight: contentHeight

            ScrollBar.vertical: ScrollBar { }

            delegate: Item {
                id: item

                required property int index
                required property string text
                required property bool done
                required property var model
                property bool editing: false

                width: ListView.view.width
                height: 40

                RowLayout {
                    anchors.fill: parent
                    spacing: 8
                    visible: !item.editing

                    CheckBox {
                        text: item.text
                        checked: item.done
                        font.strikeout: checked
                        opacity: checked ? 0.6 : 1
                        Layout.fillWidth: true
                        onToggled: item.model.done = checked
                    }
                    Button {
                        text: qsTr("Edit")
                        onClicked: {
                            editor.text = item.text
                            item.editing = true
                            editor.forceActiveFocus()
                        }
                    }
                    Button {
                        text: qsTr("Delete")
                        onClicked: shown.remove(item.index)
                    }
                }
                TextField {
                    id: editor
                    anchors { left: parent.left; right: parent.right; verticalCenter: parent.verticalCenter }
                    visible: item.editing
                    onAccepted: {
                        item.editing = false
                        shown.save(item.index, text)
                    }
                    onActiveFocusChanged: if (!activeFocus) item.editing = false
                    Keys.onEscapePressed: item.editing = false
                }
            }
        }
        Label {
            text: qsTr("Nothing here")
            opacity: 0.6
            visible: list.count === 0
        }
        Button {
            text: qsTr("Clear done")
            visible: items.done > 0
            onClicked: items.clearDone()
        }
        Item {
            Layout.fillHeight: true
            Layout.preferredHeight: 0
        }
    }
}
