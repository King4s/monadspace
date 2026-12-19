import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.components as PlasmaComponents
import org.kde.kirigami as Kirigami
import org.kde.plasma.plasma5support as P5Support

PlasmoidItem {
    id: root

    // Always show ONE tiny icon in the panel/tray; clicking it expands UPWARDS!
    preferredRepresentation: compactRepresentation
    switchWidth: Kirigami.Units.gridUnit * 20
    switchHeight: Kirigami.Units.gridUnit * 16

    property var stateObj: ({
        screens: [],
        windows: [],
        workspaces: [],
        num_workspaces: 4,
        workspace_model: "xmonad_global",
        backend_active: "emulated",
        scratchpad_visible: false
    })

    // OS-language strings loaded dynamically from `kde-xmonad i18n`
    property var trMap: ({
        app_title: "MonadSpace",
        screen: "Screen",
        windows: "Windows",
        swap_screens: "Swap",
        cycle_layout: "Layout",
        scratchpad: "Scratchpad",
        snapshot: "Recipe",
        quick_switcher: "Jump",
        settings: "Settings",
        no_windows: "No open windows"
    })

    function t(key, fallback) {
        return (root.trMap && root.trMap[key]) ? root.trMap[key] : (fallback || key);
    }

    function cliExec(args) {
        return "sh -c 'BIN=$(command -v monadspace 2>/dev/null || echo \"$HOME/.local/bin/monadspace\"); exec \"$BIN\" " + args + "'";
    }

    // Load OS-localized strings once at startup
    P5Support.DataSource {
        id: i18nSource
        engine: "executable"
        connectedSources: [root.cliExec("i18n")]
        onNewData: function (sourceName, data) {
            if (data["exit code"] === 0 && data.stdout) {
                try {
                    var parsed = JSON.parse(data.stdout);
                    if (parsed && typeof parsed === "object") {
                        root.trMap = parsed;
                    }
                } catch (e) {}
            }
            disconnectSource(sourceName);
        }
    }

    // Lightweight live state refresh (only runs faster when popup is expanded)
    P5Support.DataSource {
        id: stateSource
        engine: "executable"
        connectedSources: [root.cliExec("json")]
        interval: root.expanded ? 500 : 1800
        onNewData: function (sourceName, data) {
            if (data["exit code"] === 0 && data.stdout) {
                try {
                    var parsed = JSON.parse(data.stdout);
                    if (parsed && typeof parsed === "object") {
                        root.stateObj = parsed;
                    }
                } catch (e) {}
            }
        }
    }

    P5Support.DataSource {
        id: actionSource
        engine: "executable"
        connectedSources: []
        onNewData: function (sourceName, data) {
            disconnectSource(sourceName);
            stateSource.connectedSources = [];
            stateSource.connectedSources = [root.cliExec("json")];
        }
        function run(args) {
            connectSource(root.cliExec(args));
        }
    }

    function wsLabel(wsId) {
        var list = root.stateObj.workspaces || [];
        for (var i = 0; i < list.length; i++) {
            if (Number(list[i].id) === wsId && list[i].name) {
                return list[i].name;
            }
        }
        return String(wsId);
    }

    function windowCount(screenIdx, wsId) {
        var wins = root.stateObj.windows || [];
        var globalMode = (root.stateObj.workspace_model === "xmonad_global");
        var count = 0;
        for (var i = 0; i < wins.length; i++) {
            var w = wins[i];
            if (Number(w.ws) === wsId && (globalMode || Number(w.screen) === screenIdx)) {
                count++;
            }
        }
        return count;
    }

    function badgeText() {
        var scrs = root.stateObj.screens || [];
        if (scrs.length === 0) return "";
        var parts = [];
        for (var i = 0; i < scrs.length; i++) {
            parts.push(String(scrs[i].active_ws));
        }
        return parts.join("·");
    }

    // === COMPACT PANEL / SYSTEM-TRAY ICON (tiny single icon, expands UPWARDS on click!) ===
    compactRepresentation: Item {
        id: compactRoot
        Layout.minimumWidth: Kirigami.Units.iconSizes.medium
        Layout.preferredWidth: Kirigami.Units.iconSizes.medium + 6
        Layout.maximumWidth: Kirigami.Units.iconSizes.medium + 10
        Layout.fillHeight: true

        Kirigami.Icon {
            id: trayIcon
            anchors.centerIn: parent
            width: Kirigami.Units.iconSizes.smallMedium
            height: Kirigami.Units.iconSizes.smallMedium
            source: "preferences-desktop-virtual"
            active: mouseArea.containsMouse || root.expanded
        }

        // Tiny workspace-number pill badge in bottom-right corner of the icon
        Rectangle {
            visible: root.badgeText().length > 0
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.margins: 1
            radius: 4
            color: Kirigami.Theme.highlightColor
            width: Math.max(14, badgeLbl.implicitWidth + 6)
            height: 13

            PlasmaComponents.Label {
                id: badgeLbl
                anchors.centerIn: parent
                text: root.badgeText()
                font.pixelSize: 9
                font.bold: true
                color: Kirigami.Theme.highlightedTextColor
            }
        }

        MouseArea {
            id: mouseArea
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.MiddleButton
            onClicked: function (mouse) {
                if (mouse.button === Qt.MiddleButton) {
                    actionSource.run("swap");
                } else {
                    root.expanded = !root.expanded;
                }
            }
        }

        PlasmaComponents.ToolTip.visible: mouseArea.containsMouse && !root.expanded
        PlasmaComponents.ToolTip.text: root.t("app_title", "Xmonad Workspaces") +
            (root.badgeText().length > 0 ? " [" + root.badgeText() + "]" : "")
    }

    // === UPWARD-EXPANDING POPUP ===
    fullRepresentation: ColumnLayout {
        Layout.minimumWidth: Kirigami.Units.gridUnit * 24
        Layout.preferredWidth: Kirigami.Units.gridUnit * 26
        Layout.minimumHeight: Kirigami.Units.gridUnit * 16
        Layout.preferredHeight: Kirigami.Units.gridUnit * 20
        spacing: Kirigami.Units.smallSpacing

        // Header
        RowLayout {
            Layout.fillWidth: true
            Kirigami.Heading {
                level: 4
                text: root.t("app_title", "MonadSpace")
                Layout.fillWidth: true
            }
            PlasmaComponents.Label {
                text: (root.stateObj.workspace_model || "xmonad_global")
                opacity: 0.7
                font.pixelSize: 11
            }
        }

        // Update available banner (shown only when a newer GitHub release is detected)
        PlasmaComponents.Button {
            visible: Boolean(root.stateObj.update_available && root.stateObj.update_available.latest_version)
            Layout.fillWidth: true
            highlighted: true
            text: "⬆ " + root.t("update_available", "Update available") + ": v" +
                  ((root.stateObj.update_available && root.stateObj.update_available.latest_version) || "")
            onClicked: {
                var url = root.stateObj.update_available && root.stateObj.update_available.release_url;
                if (url) {
                    Qt.openUrlExternally(url);
                }
            }
        }

        // Per-monitor workspace selectors
        Repeater {
            model: root.stateObj.screens || []
            delegate: ColumnLayout {
                required property var modelData
                Layout.fillWidth: true
                spacing: 4

                RowLayout {
                    Layout.fillWidth: true
                    PlasmaComponents.Label {
                        text: modelData.label + "  (" + (modelData.layout || "tall") + ")"
                        font.bold: true
                        color: Kirigami.Theme.highlightColor
                        Layout.fillWidth: true
                    }
                    PlasmaComponents.ToolButton {
                        text: "⊞"
                        PlasmaComponents.ToolTip.text: root.t("cycle_layout", "Cycle layout")
                        PlasmaComponents.ToolTip.visible: hovered
                        onClicked: actionSource.run("layout " + modelData.idx)
                    }
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 4
                    Repeater {
                        model: Number(root.stateObj.num_workspaces || 4)
                        delegate: PlasmaComponents.Button {
                            required property int index
                            readonly property int wsId: index + 1
                            readonly property bool isActive: Number(modelData.active_ws) === wsId
                            readonly property int cnt: root.windowCount(modelData.idx, wsId)

                            text: wsId + ": " + root.wsLabel(wsId) + (cnt > 0 ? " (" + cnt + ")" : "")
                            highlighted: isActive
                            checked: isActive
                            onClicked: actionSource.run("switch " + modelData.idx + " " + wsId)
                        }
                    }
                }
            }
        }

        // Quick action row
        Flow {
            Layout.fillWidth: true
            spacing: 4

            PlasmaComponents.Button {
                text: "⇄ " + root.t("swap_screens", "Swap")
                onClicked: actionSource.run("swap")
            }
            PlasmaComponents.Button {
                text: "⚡ " + root.t("scratchpad", "Scratchpad")
                highlighted: Boolean(root.stateObj.scratchpad_visible)
                onClicked: actionSource.run("scratchpad")
            }
            PlasmaComponents.Button {
                text: "📸 " + root.t("snapshot", "Recipe")
                onClicked: actionSource.run("snapshot 0")
            }
            PlasmaComponents.Button {
                text: "🔍 " + root.t("quick_switcher", "Jump")
                onClicked: {
                    root.expanded = false;
                    actionSource.run("jump");
                }
            }
            PlasmaComponents.Button {
                icon.name: "configure"
                text: root.t("settings", "Settings")
                onClicked: {
                    root.expanded = false;
                    actionSource.run("config");
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // Open windows list
        PlasmaComponents.Label {
            text: root.t("windows", "Windows") + " (" + (root.stateObj.windows ? root.stateObj.windows.length : 0) + ")"
            font.bold: true
            opacity: 0.85
        }

        ListView {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: root.stateObj.windows || []
            delegate: PlasmaComponents.ItemDelegate {
                required property var modelData
                width: ListView.view.width
                text: "[S" + (modelData.screen + 1) + " WS " + modelData.ws + "] " +
                      modelData.resource_class + " — " + modelData.caption
                highlighted: !modelData.minimized
                onClicked: {
                    actionSource.run("focus " + modelData.id);
                    root.expanded = false;
                }
            }
        }
    }
}
