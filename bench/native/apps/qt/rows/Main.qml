import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Rows

ApplicationWindow {
    width: 800
    height: 600
    visible: true
    title: qsTr("Rows")

    Rows { id: rows }

    header: Item {
        implicitHeight: 96

        ColumnLayout {
            anchors { fill: parent; margins: 16 }
            spacing: 8

            TextField {
                placeholderText: qsTr("Filter")
                Layout.fillWidth: true
                onTextEdited: {
                    rows.setFilterFixedString(text)
                    list.positionViewAtBeginning()
                }
            }
            Label { text: qsTr("%1 of %2").arg(list.count).arg(rows.total) }
        }
    }

    ListView {
        id: list
        anchors.fill: parent
        model: rows
        clip: true
        reuseItems: true

        ScrollBar.vertical: ScrollBar { }

        delegate: Item {
            required property int number
            required property string label

            width: ListView.view.width
            height: 32

            Label {
                x: 16
                width: 64
                anchors.verticalCenter: parent.verticalCenter
                text: parent.number
                opacity: 0.6
            }
            Label {
                x: 80
                anchors.verticalCenter: parent.verticalCenter
                text: parent.label
            }
        }
    }
}
