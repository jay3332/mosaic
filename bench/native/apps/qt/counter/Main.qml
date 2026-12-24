import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: window

    property int count: 0

    width: 800
    height: 600
    visible: true
    title: qsTr("Counter")

    ColumnLayout {
        anchors.centerIn: parent
        spacing: 16

        Label {
            text: window.count
            font.pixelSize: 40
            Layout.alignment: Qt.AlignHCenter
        }
        RowLayout {
            spacing: 8

            Button {
                text: qsTr("Less")
                enabled: window.count > 0
                onClicked: window.count--
            }
            Button {
                text: qsTr("More")
                onClicked: window.count++
            }
        }
    }
}
