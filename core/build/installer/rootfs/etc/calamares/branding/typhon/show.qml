import QtQuick

Rectangle {
    color: "#0b0b0e"
    Image {
        id: logo
        source: "logo.png"
        anchors.centerIn: parent
        width: 180
        height: 180
        fillMode: Image.PreserveAspectFit
    }
    Text {
        anchors.top: logo.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.topMargin: 24
        color: "#f4f4f5"
        text: "Đang cài Typhon Linux…"
    }
}
