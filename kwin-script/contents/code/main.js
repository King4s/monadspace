// kde-xmonad-workspaces v0.4.0 — KWin Script (Plasma 6 + Plasma 5 compat)
//
// Features:
//  1. Taskbar & Alt+Tab isolation (skipTaskbar + skipSwitcher) + userMinimized preservation.
//  2. Workspace models: "xmonad_global" (true greedyView swap) or "per_screen".
//  3. Per-workspace layout cycling (Meta+Alt+Space): tall / monocle / floating.
//  4. Named Scratchpad (Meta+Alt+T): floating dropdown window on active screen across all WS.
//  5. Collapsible bar support ("full" top-center, "mini" compact top-right pill with 0 wasted
//     height, or "hidden" in system tray).
//  6. Quick-Switcher shortcut (Meta+Alt+G) + focus_window command.
//  7. Pending launch routing for slow apps + Plasma 6.7+ native backend auto-detection.

(function () {
    "use strict";

    var DAEMON_SVC = "io.monadspace.Daemon";
    var DAEMON_PATH = "/Manager";
    var DAEMON_IFACE = "io.monadspace.Manager";

    var cfg = {
        num_workspaces: 4,
        workspace_model: "xmonad_global",
        backend: "auto",
        bar_mode: "hidden",
        virtual_split_screens: "auto",
        auto_tile: true,
        hide_from_taskbar: true,
        show_osd: true,
        panel_top_margin: 6,
        panel_bottom_margin: 48,
        scratchpad: {
            cmd: ["konsole", "--separate", "-p", "LocalTabTitleFormat=MonadSpaceScratchpad"],
            match: "monadspacescratchpad",
            width_pct: 0.62,
            height_pct: 0.58
        },
        workspaces: [
            { id: 1, name: "Web", layout: "monocle" },
            { id: 2, name: "Editor", layout: "tall" },
            { id: 3, name: "Filer", layout: "tall" },
            { id: 4, name: "Terminal", layout: "tall" }
        ],
        rules: [
            { match: "firefox",     screen: 0, ws: 1 },
            { match: "chromium",    screen: 0, ws: 1 },
            { match: "kate",        screen: 0, ws: 2 },
            { match: "kwrite",      screen: 0, ws: 2 },
            { match: "code",        screen: 0, ws: 2 },
            { match: "dolphin",     screen: 1, ws: 3 },
            { match: "konsole",     screen: 1, ws: 4 }
        ]
    };

    var activeWsByScreen = {};       // screenIdx (int) -> wsNum (1..N)
    var layoutByWs = {};             // wsNum (int) -> "tall" | "monocle" | "floating"
    var windowTags = {};             // internalId -> { screenIdx: int, ws: int }
    var userMinimized = {};          // internalId -> bool
    var scriptHidden = {};           // internalId -> bool
    var scriptTouchingMinimize = {}; // internalId -> bool
    var wiredWindows = {};           // internalId -> bool
    var barMode = "hidden";          // "full" | "mini" | "hidden"
    var scratchpadVisible = false;
    var scratchpadPid = 0;
    var scratchpadWinId = "";
    var lastFocusedScreenIdx = 0;
    var trMap = {
        screen: "Screen",
        left: "Left",
        right: "Right",
        osd_swapped: "Swapped screens",
        osd_restored: "Restored all windows",
        osd_scratchpad_show: "Scratchpad: shown",
        osd_scratchpad_hide: "Scratchpad: hidden",
        osd_scratchpad_start: "Starting Scratchpad...",
        osd_layout: "Layout",
        osd_focus: "Focus"
    };

    function t(key, fallback) {
        return (trMap && trMap[key]) ? String(trMap[key]) : (fallback || key);
    }

    function pullStringsFromDaemon() {
        try {
            callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "GetStrings", function (jsonStr) {
                if (!jsonStr) return;
                try {
                    var parsed = JSON.parse(String(jsonStr));
                    if (parsed && typeof parsed === "object") {
                        trMap = parsed;
                        reportStateToDaemon();
                    }
                } catch (e) {}
            });
        } catch (e) {}
    }

    // --- Plasma 6 / Plasma 5 compatibility helpers ---
    var isPlasma6 = (typeof workspace.windowList === "function");

    function getWindowList() {
        return isPlasma6 ? workspace.windowList() : workspace.clientList();
    }

    function getActiveWindow() {
        return isPlasma6 ? workspace.activeWindow : workspace.activeClient;
    }

    function setActiveWindow(win) {
        if (!win) return;
        try {
            if (isPlasma6) {
                workspace.activeWindow = win;
            } else {
                workspace.activeClient = win;
            }
        } catch (e) {}
    }

    function hasNativePerOutputDesktops() {
        try {
            if (isPlasma6 &&
                workspace.screens && workspace.screens.length >= 2 &&
                typeof workspace.currentDesktopForScreen === "function" &&
                typeof workspace.setCurrentDesktopForScreen === "function") {
                return true;
            }
        } catch (e) {}
        return false;
    }

    function activeBackend() {
        var req = String(cfg.backend || "auto");
        if (req === "emulated") return "emulated";
        if ((req === "native_67" || req === "auto") && hasNativePerOutputDesktops()) {
            return "native_67";
        }
        return "emulated";
    }

    function isGlobalModel() {
        return String(cfg.workspace_model || "xmonad_global") === "xmonad_global";
    }

    function getPhysicalScreens() {
        if (isPlasma6 && workspace.screens && workspace.screens.length > 0) {
            var arr = [];
            for (var i = 0; i < workspace.screens.length; i++) {
                var o = workspace.screens[i];
                arr.push({
                    output: o,
                    name: String(o.name || ("Screen-" + i)),
                    geometry: {
                        x: o.geometry.x,
                        y: o.geometry.y,
                        width: o.geometry.width,
                        height: o.geometry.height
                    }
                });
            }
            return arr;
        }
        var count = workspace.numScreens || 1;
        var out = [];
        for (var j = 0; j < count; j++) {
            var rect = workspace.clientArea(0, j, 0);
            out.push({
                output: j,
                name: "Screen-" + (j + 1),
                geometry: { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
            });
        }
        return out;
    }

    function isPanelWindow(win) {
        if (!win) return false;
        var cls = String(win.resourceClass || "").toLowerCase();
        var name = String(win.resourceName || "").toLowerCase();
        var cap = String(win.caption || "").toLowerCase();
        return (
            cls.indexOf("kde-xmonad-panel") !== -1 ||
            name.indexOf("kde-xmonad-panel") !== -1 ||
            cap === "kde xmonad workspaces"
        );
    }

    function isQuickSwitcherWindow(win) {
        if (!win) return false;
        var cap = String(win.caption || "").toLowerCase();
        return cap.indexOf("monadspace") !== -1 && (cap.indexOf("quick-switcher") !== -1 || cap.indexOf("hurtig-skifter") !== -1 || cap.indexOf("schnellwechsel") !== -1);
    }

    function isScratchpadWindow(win) {
        if (!win) return false;
        if (scratchpadWinId && String(win.internalId) === scratchpadWinId) return true;
        if (scratchpadPid > 0 && Number(win.pid) === scratchpadPid) {
            scratchpadWinId = String(win.internalId);
            return true;
        }
        var sp = cfg.scratchpad || {};
        var needle = String(sp.match || "xmonadscratchpad").toLowerCase();
        if (!needle) return false;
        var cls = String(win.resourceClass || "").toLowerCase();
        var name = String(win.resourceName || "").toLowerCase();
        var cap = String(win.caption || "").toLowerCase();
        if (cls.indexOf(needle) !== -1 || name.indexOf(needle) !== -1 || cap.indexOf(needle) !== -1) {
            scratchpadWinId = String(win.internalId);
            return true;
        }
        return false;
    }

    function isFullPanelPresent() {
        if (barMode !== "full") return false;
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (isPanelWindow(w) && !w.minimized && (w.frameGeometry.width || 0) >= 280) {
                return true;
            }
        }
        return false;
    }

    var panelPositioningGuard = false;
    var wiredPanelWindows = {};

    function positionPanelWindow(win) {
        if (!isPanelWindow(win) || panelPositioningGuard) return;
        var id = String(win.internalId);
        if (!wiredPanelWindows[id] && win.frameGeometryChanged) {
            wiredPanelWindows[id] = true;
            win.frameGeometryChanged.connect(function () {
                if (!panelPositioningGuard) {
                    positionPanelWindow(win);
                }
            });
        }
        var phys = getPhysicalScreens();
        if (!phys || phys.length === 0) return;
        var g = phys[0].geometry;
        try {
            win.keepAbove = true;
            win.skipTaskbar = true;
            win.skipPager = true;
            win.skipSwitcher = true;
            win.onAllDesktops = true;
        } catch (e) {}
        var fg = win.frameGeometry;
        var w = Math.min(fg.width || 960, g.width - 24);
        var h = Math.max(28, fg.height || 40);
        var xPos;
        if (barMode === "mini" || w < 280) {
            xPos = g.x + Math.max(8, g.width - w - 12);
        } else {
            xPos = g.x + Math.round((g.width - w) / 2);
        }
        if (Math.abs(Math.round(fg.x) - Math.round(xPos)) <= 2 && Math.abs(Math.round(fg.y) - (g.y + 4)) <= 2) {
            return;
        }
        panelPositioningGuard = true;
        try {
            win.frameGeometry = {
                x: Math.round(xPos),
                y: g.y + 4,
                width: Math.round(w),
                height: Math.round(h)
            };
        } catch (e) {
        } finally {
            panelPositioningGuard = false;
        }
    }

    function positionQuickSwitcherWindow(win) {
        if (!isQuickSwitcherWindow(win)) return;
        var screens = getLogicalScreens();
        var scr = screens[activeScreenIdx()] || screens[0];
        if (!scr) return;
        var g = scr.physical ? scr.physical.geometry : scr.workArea;
        try {
            win.keepAbove = true;
            win.skipTaskbar = true;
            win.skipPager = true;
        } catch (e) {}
        var w = Math.min(540, g.width - 40);
        var h = Math.min(480, g.height - 80);
        try {
            win.frameGeometry = {
                x: g.x + Math.round((g.width - w) / 2),
                y: g.y + Math.round((g.height - h) / 3),
                width: Math.round(w),
                height: Math.round(h)
            };
        } catch (e) {}
        setActiveWindow(win);
    }

    function positionAllPanelWindows() {
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            if (isPanelWindow(list[i])) {
                positionPanelWindow(list[i]);
            }
        }
    }

    function getLogicalScreens() {
        var phys = getPhysicalScreens();
        var topM = isFullPanelPresent() ? Number(cfg.panel_top_margin || 52) : 6;
        var botM = Number(cfg.panel_bottom_margin || 48);

        var splitMode = cfg.virtual_split_screens;
        var wantSplit = false;
        if (phys.length === 1) {
            if (splitMode === 2 || splitMode === true) {
                wantSplit = true;
            } else if (splitMode === "auto" && phys[0].geometry.width >= 1280) {
                wantSplit = true;
            }
        }

        if (wantSplit) {
            var g = phys[0].geometry;
            var halfW = Math.floor(g.width / 2);
            var usableY = g.y + topM;
            var usableH = Math.max(250, g.height - topM - botM);
            return [
                {
                    idx: 0,
                    key: phys[0].name + ":L",
                    label: t("screen", "Screen") + " 1 (" + t("left", "Left") + ")",
                    physical: phys[0],
                    virtualSplit: true,
                    workArea: { x: g.x + 8, y: usableY + 4, width: halfW - 14, height: usableH - 8 }
                },
                {
                    idx: 1,
                    key: phys[0].name + ":R",
                    label: t("screen", "Screen") + " 2 (" + t("right", "Right") + ")",
                    physical: phys[0],
                    virtualSplit: true,
                    workArea: { x: g.x + halfW + 6, y: usableY + 4, width: g.width - halfW - 14, height: usableH - 8 }
                }
            ];
        }

        var logical = [];
        for (var i = 0; i < phys.length; i++) {
            var pg = phys[i].geometry;
            logical.push({
                idx: i,
                key: phys[i].name,
                label: t("screen", "Screen") + " " + (i + 1) + " (" + phys[i].name + ")",
                physical: phys[i],
                virtualSplit: false,
                workArea: {
                    x: pg.x + 8,
                    y: pg.y + topM + 4,
                    width: pg.width - 16,
                    height: Math.max(250, pg.height - topM - botM - 8)
                }
            });
        }
        return logical;
    }

    function maxWorkspaces() {
        var n = Number(cfg.num_workspaces || 4);
        return Math.max(1, Math.min(9, n));
    }

    function wsName(wsNum) {
        var list = cfg.workspaces || [];
        for (var i = 0; i < list.length; i++) {
            if (Number(list[i].id) === wsNum && list[i].name) {
                return String(list[i].name);
            }
        }
        return "Workspace " + wsNum;
    }

    function wsLayout(wsNum) {
        if (layoutByWs[wsNum]) return layoutByWs[wsNum];
        var list = cfg.workspaces || [];
        for (var i = 0; i < list.length; i++) {
            if (Number(list[i].id) === wsNum && list[i].layout) {
                return String(list[i].layout);
            }
        }
        return cfg.auto_tile ? "tall" : "floating";
    }

    function getCurrentWs(screenIdx) {
        if (activeWsByScreen[screenIdx] === undefined) {
            activeWsByScreen[screenIdx] = Math.min(screenIdx + 1, maxWorkspaces());
        }
        return activeWsByScreen[screenIdx];
    }

    function isExcludedWindow(win) {
        if (!win) return true;
        if (isPanelWindow(win) || isQuickSwitcherWindow(win) || isScratchpadWindow(win)) return true;
        if (!win.normalWindow) return true;
        if (win.skipPager || win.specialWindow || win.desktopWindow || win.dock || win.popupWindow) {
            return true;
        }
        var cls = String(win.resourceClass || "").toLowerCase();
        var name = String(win.resourceName || "").toLowerCase();
        var cap = String(win.caption || "").toLowerCase();
        if (cls.indexOf("kde-xmonad-panel") !== -1 ||
            name.indexOf("kde-xmonad-panel") !== -1 ||
            cls.indexOf("monadspace") !== -1 ||
            name.indexOf("monadspace") !== -1 ||
            cap.indexOf("monadspace") !== -1 ||
            cls.indexOf("plasmashell") !== -1 ||
            cls.indexOf("krunner") !== -1 ||
            cls.indexOf("plasmawindowed") !== -1) {
            return true;
        }
        return false;
    }

    // --- Scratchpad (xmonad NamedScratchpad) ---
    function findScratchpadWindow() {
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            if (isScratchpadWindow(list[i])) return list[i];
        }
        return null;
    }

    function showScratchpadWindow(win) {
        var screens = getLogicalScreens();
        var scr = screens[activeScreenIdx()] || screens[0];
        if (!scr) return;
        var sp = cfg.scratchpad || {};
        var wPct = Number(sp.width_pct || 0.62);
        var hPct = Number(sp.height_pct || 0.58);
        var base = scr.physical ? scr.physical.geometry : scr.workArea;
        var w = Math.max(360, Math.round(base.width * wPct));
        var h = Math.max(260, Math.round(base.height * hPct));
        try {
            win.keepAbove = true;
            win.skipTaskbar = false;
            win.skipSwitcher = false;
            win.onAllDesktops = true;
            win.minimized = false;
            win.frameGeometry = {
                x: base.x + Math.round((base.width - w) / 2),
                y: base.y + Math.round((base.height - h) / 2),
                width: w,
                height: h
            };
        } catch (e) {}
        setActiveWindow(win);
        scratchpadVisible = true;
    }

    function hideScratchpadWindow(win) {
        try {
            win.keepAbove = false;
            win.skipTaskbar = true;
            win.skipSwitcher = true;
            win.minimized = true;
        } catch (e) {}
        scratchpadVisible = false;
    }

    function toggleScratchpad() {
        var win = findScratchpadWindow();
        if (!win) {
            showOSD("Starter Scratchpad...");
            try {
                callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "EnsureScratchpad", function (pid) {
                    if (Number(pid) > 0) {
                        scratchpadPid = Number(pid);
                        var wNow = findScratchpadWindow();
                        if (wNow) {
                            showScratchpadWindow(wNow);
                            reportStateToDaemon();
                        }
                    }
                });
            } catch (e) {}
            return;
        }
        if (win.minimized) {
            showScratchpadWindow(win);
            showOSD("Scratchpad: vist");
        } else {
            hideScratchpadWindow(win);
            showOSD("Scratchpad: skjult");
        }
        reportStateToDaemon();
    }

    // --- Visibility & Taskbar/Switcher Isolation + userMinimized tracking ---
    function wireWindowSignals(win) {
        if (!win || isExcludedWindow(win)) return;
        var id = String(win.internalId);
        if (wiredWindows[id]) return;
        wiredWindows[id] = true;

        if (win.minimizedChanged) {
            win.minimizedChanged.connect(function () {
                if (scriptTouchingMinimize[id]) return;
                if (!scriptHidden[id]) {
                    userMinimized[id] = Boolean(win.minimized);
                    reportStateToDaemon();
                }
            });
        }
    }

    function setWindowWorkspaceVisibility(win, shouldShow) {
        if (!win || isExcludedWindow(win)) return;
        var id = String(win.internalId);
        wireWindowSignals(win);

        var hideTaskbar = Boolean(cfg.hide_from_taskbar !== false);
        scriptTouchingMinimize[id] = true;
        try {
            if (shouldShow) {
                scriptHidden[id] = false;
                if (hideTaskbar) {
                    try { win.skipTaskbar = false; } catch (e) {}
                    try { win.skipSwitcher = false; } catch (e) {}
                }
                win.minimized = Boolean(userMinimized[id]);
            } else {
                scriptHidden[id] = true;
                if (hideTaskbar) {
                    try { win.skipTaskbar = true; } catch (e) {}
                    try { win.skipSwitcher = true; } catch (e) {}
                }
                win.minimized = true;
            }
        } finally {
            scriptTouchingMinimize[id] = false;
        }
    }

    function detectScreenIdxOfWindow(win, screens) {
        if (!screens || screens.length === 0) return 0;
        if (screens[0].virtualSplit) {
            var fg = win.frameGeometry;
            var centerX = fg.x + (fg.width / 2);
            var splitX = screens[0].physical.geometry.x + Math.floor(screens[0].physical.geometry.width / 2);
            return centerX >= splitX ? 1 : 0;
        }
        if (isPlasma6 && win.output) {
            for (var i = 0; i < screens.length; i++) {
                if (screens[i].physical.name === String(win.output.name)) {
                    return i;
                }
            }
        } else if (!isPlasma6 && typeof win.screen === "number") {
            return Math.max(0, Math.min(screens.length - 1, win.screen));
        }
        return 0;
    }

    function activeScreenIdx() {
        var screens = getLogicalScreens();
        var w = getActiveWindow();
        if (w && !isExcludedWindow(w)) {
            var id = String(w.internalId);
            if (windowTags[id]) {
                lastFocusedScreenIdx = Math.min(windowTags[id].screenIdx, screens.length - 1);
                return lastFocusedScreenIdx;
            }
            lastFocusedScreenIdx = detectScreenIdxOfWindow(w, screens);
            return lastFocusedScreenIdx;
        }
        return Math.min(lastFocusedScreenIdx, Math.max(0, screens.length - 1));
    }

    function matchRule(win) {
        var rules = cfg.rules || [];
        var cls = String(win.resourceClass || "").toLowerCase();
        var name = String(win.resourceName || "").toLowerCase();
        var cap = String(win.caption || "").toLowerCase();
        for (var i = 0; i < rules.length; i++) {
            var r = rules[i];
            var needle = String(r.match || "").toLowerCase();
            if (!needle) continue;
            if (cls.indexOf(needle) !== -1 || name.indexOf(needle) !== -1 || cap.indexOf(needle) !== -1) {
                return r;
            }
        }
        return null;
    }

    function setWindowGeometry(win, rect) {
        try {
            if (win.maximizeMode && win.setMaximize) {
                win.setMaximize(false, false);
            }
            win.frameGeometry = {
                x: Math.round(rect.x),
                y: Math.round(rect.y),
                width: Math.max(200, Math.round(rect.width)),
                height: Math.max(150, Math.round(rect.height))
            };
        } catch (e) {}
    }

    function placeWindowOnScreen(win, targetScreen, wsNum) {
        if (!targetScreen) return;
        if (!targetScreen.virtualSplit && isPlasma6 && targetScreen.physical && targetScreen.physical.output) {
            try {
                if (win.output !== targetScreen.physical.output && workspace.sendClientToScreen) {
                    workspace.sendClientToScreen(win, targetScreen.physical.output);
                }
            } catch (e) {}
        }
        var layout = wsLayout(wsNum);
        if (layout !== "floating" && (targetScreen.virtualSplit || cfg.auto_tile)) {
            setWindowGeometry(win, targetScreen.workArea);
        }
    }

    function tileScreen(screenIdx) {
        var screens = getLogicalScreens();
        if (screenIdx < 0 || screenIdx >= screens.length) return;
        var scr = screens[screenIdx];
        var ws = getCurrentWs(screenIdx);
        var layout = wsLayout(ws);
        if (layout === "floating") return;
        if (!cfg.auto_tile && layout === "tall") return;

        var visible = [];
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (isExcludedWindow(w)) continue;
            var id = String(w.internalId);
            var tag = windowTags[id];
            if (tag && tag.screenIdx === screenIdx && tag.ws === ws && !w.minimized && !scriptHidden[id]) {
                visible.push(w);
            }
        }
        if (visible.length === 0) return;

        var area = scr.workArea;
        if (layout === "monocle" || visible.length === 1) {
            for (var m = 0; m < visible.length; m++) {
                setWindowGeometry(visible[m], area);
            }
            return;
        }

        // "tall" layout: master-stack or vertical stack for narrow split screens
        var gap = 8;
        if (area.width >= area.height * 1.15) {
            var masterW = Math.floor(area.width * 0.55) - Math.floor(gap / 2);
            var stackW = area.width - masterW - gap;
            setWindowGeometry(visible[0], {
                x: area.x, y: area.y, width: masterW, height: area.height
            });
            var stackCount = visible.length - 1;
            var stackH = Math.floor((area.height - gap * (stackCount - 1)) / stackCount);
            for (var k = 1; k < visible.length; k++) {
                setWindowGeometry(visible[k], {
                    x: area.x + masterW + gap,
                    y: area.y + (k - 1) * (stackH + gap),
                    width: stackW,
                    height: stackH
                });
            }
        } else {
            var eachH = Math.floor((area.height - gap * (visible.length - 1)) / visible.length);
            for (var j = 0; j < visible.length; j++) {
                setWindowGeometry(visible[j], {
                    x: area.x,
                    y: area.y + j * (eachH + gap),
                    width: area.width,
                    height: eachH
                });
            }
        }
    }

    function cycleLayoutOnScreen(screenIdx) {
        var screens = getLogicalScreens();
        if (screenIdx < 0 || screenIdx >= screens.length) screenIdx = activeScreenIdx();
        var ws = getCurrentWs(screenIdx);
        var order = ["tall", "monocle", "floating"];
        var cur = wsLayout(ws);
        var nextIdx = (order.indexOf(cur) + 1) % order.length;
        var nxt = order[nextIdx];
        layoutByWs[ws] = nxt;
        tileScreen(screenIdx);
        showOSD("WS " + ws + " (" + wsName(ws) + ") — Layout: " + nxt);
        reportStateToDaemon();
    }

    function showOSD(text) {
        if (!cfg.show_osd) return;
        try {
            callDBus(
                "org.kde.plasmashell",
                "/org/kde/osdService",
                "org.kde.osdService",
                "showText",
                "preferences-desktop-virtual",
                String(text)
            );
        } catch (e) {}
    }

    function notifyDaemonWorkspaceEntered(scr, wsNum) {
        try {
            callDBus(
                DAEMON_SVC,
                DAEMON_PATH,
                DAEMON_IFACE,
                "OnWorkspaceEntered",
                Number(scr.idx),
                String(scr.key),
                String(scr.label),
                Number(wsNum),
                wsName(wsNum)
            );
        } catch (e) {}
    }

    function notifyDaemonWorkspaceLeft(scr, oldWsNum) {
        try {
            callDBus(
                DAEMON_SVC,
                DAEMON_PATH,
                DAEMON_IFACE,
                "OnWorkspaceLeft",
                Number(scr.idx),
                Number(oldWsNum),
                wsName(oldWsNum)
            );
        } catch (e) {}
    }

    function reportStateToDaemon() {
        var screens = getLogicalScreens();
        var screenStates = [];
        for (var i = 0; i < screens.length; i++) {
            var curWs = getCurrentWs(screens[i].idx);
            screenStates.push({
                idx: screens[i].idx,
                key: screens[i].key,
                label: screens[i].label,
                virtual_split: screens[i].virtualSplit,
                active_ws: curWs,
                active_ws_name: wsName(curWs),
                layout: wsLayout(curWs)
            });
        }

        var activeWin = getActiveWindow();
        var activeId = activeWin ? String(activeWin.internalId) : "";
        var winStates = [];
        var list = getWindowList();
        for (var j = 0; j < list.length; j++) {
            var w = list[j];
            if (isExcludedWindow(w)) continue;
            var id = String(w.internalId);
            var tag = windowTags[id] || { screenIdx: 0, ws: 1 };
            winStates.push({
                id: id,
                resource_class: String(w.resourceClass || ""),
                resource_name: String(w.resourceName || ""),
                caption: String(w.caption || ""),
                screen: tag.screenIdx,
                ws: tag.ws,
                minimized: Boolean(w.minimized),
                user_minimized: Boolean(userMinimized[id]),
                skip_taskbar: Boolean(w.skipTaskbar),
                skip_switcher: Boolean(w.skipSwitcher),
                active: (id === activeId)
            });
        }

        var layoutsMap = {};
        for (var n = 1; n <= maxWorkspaces(); n++) {
            layoutsMap[String(n)] = wsLayout(n);
        }

        var spWin = findScratchpadWindow();
        var payload = JSON.stringify({
            version: "2026.1219.1900",
            desktop_backend: "kwin",
            workspace_model: isGlobalModel() ? "xmonad_global" : "per_screen",
            backend_active: activeBackend(),
            native_67_available: hasNativePerOutputDesktops(),
            hide_from_taskbar: Boolean(cfg.hide_from_taskbar !== false),
            bar_mode: barMode,
            scratchpad_running: Boolean(spWin),
            scratchpad_visible: Boolean(spWin && !spWin.minimized),
            num_workspaces: maxWorkspaces(),
            workspaces: cfg.workspaces || [],
            layouts: layoutsMap,
            screens: screenStates,
            windows: winStates,
            focused_screen: activeScreenIdx()
        });

        try {
            callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "ReportState", payload);
        } catch (e) {}
    }

    function screenCurrentlyShowingWs(wsNum, screens) {
        for (var i = 0; i < screens.length; i++) {
            if (getCurrentWs(screens[i].idx) === wsNum) {
                return screens[i].idx;
            }
        }
        return -1;
    }

    function applyTagToWindow(win, targetIdx, targetWs) {
        var screens = getLogicalScreens();
        targetIdx = Math.max(0, Math.min(screens.length - 1, Number(targetIdx)));
        targetWs = Math.max(1, Math.min(maxWorkspaces(), Number(targetWs)));

        if (isGlobalModel()) {
            var viewer = screenCurrentlyShowingWs(targetWs, screens);
            if (viewer !== -1) {
                targetIdx = viewer;
            }
        }

        var id = String(win.internalId);
        windowTags[id] = { screenIdx: targetIdx, ws: targetWs };
        placeWindowOnScreen(win, screens[targetIdx], targetWs);
        var visible = (targetWs === getCurrentWs(targetIdx));
        setWindowWorkspaceVisibility(win, visible);
        if (visible) {
            tileScreen(targetIdx);
        }
    }

    function tagAndApplyWindow(win, forceRule, checkPendingRoute) {
        if (isExcludedWindow(win)) return;
        wireWindowSignals(win);
        var screens = getLogicalScreens();
        var id = String(win.internalId);
        var tag = windowTags[id];

        if (!tag || forceRule) {
            var rule = matchRule(win);
            if (rule) {
                applyTagToWindow(win, Number(rule.screen || 0), Number(rule.ws || 1));
                return;
            }
            if (!tag) {
                var detected = detectScreenIdxOfWindow(win, screens);
                applyTagToWindow(win, detected, getCurrentWs(detected));

                if (checkPendingRoute) {
                    var cls = String(win.resourceClass || "");
                    var rname = String(win.resourceName || "");
                    try {
                        callDBus(
                            DAEMON_SVC,
                            DAEMON_PATH,
                            DAEMON_IFACE,
                            "ClaimPendingRoute",
                            cls,
                            rname,
                            function (routeJson) {
                                if (!routeJson) return;
                                try {
                                    var rt = JSON.parse(String(routeJson));
                                    if (rt && rt.ws !== undefined) {
                                        var oldScreen = windowTags[id] ? windowTags[id].screenIdx : 0;
                                        applyTagToWindow(win, Number(rt.screen || 0), Number(rt.ws));
                                        tileScreen(oldScreen);
                                        reportStateToDaemon();
                                    }
                                } catch (e) {}
                            }
                        );
                    } catch (e) {}
                }
                return;
            }
        }

        var visible = (tag.ws === getCurrentWs(tag.screenIdx));
        setWindowWorkspaceVisibility(win, visible);
        if (visible) {
            tileScreen(tag.screenIdx);
        }
    }

    function refreshScreen(screenIdx, focusTop) {
        var screens = getLogicalScreens();
        if (screenIdx < 0 || screenIdx >= screens.length) return;
        var ws = getCurrentWs(screenIdx);
        var list = getWindowList();
        var firstVisible = null;

        if (activeBackend() === "native_67" && screens[screenIdx].physical && workspace.virtualDesktops) {
            try {
                var vds = workspace.virtualDesktops;
                if (ws - 1 < vds.length) {
                    workspace.setCurrentDesktopForScreen(vds[ws - 1], screens[screenIdx].physical.output);
                }
            } catch (e) {}
        }

        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (isExcludedWindow(w)) continue;
            var id = String(w.internalId);
            var tag = windowTags[id];
            if (!tag) {
                tagAndApplyWindow(w, false, false);
                tag = windowTags[id];
            }
            if (!tag) continue;

            if (isGlobalModel() && tag.ws === ws && tag.screenIdx !== screenIdx) {
                tag.screenIdx = screenIdx;
            }

            if (tag.screenIdx === screenIdx) {
                var shouldShow = (tag.ws === ws);
                setWindowWorkspaceVisibility(w, shouldShow);
                if (shouldShow) {
                    placeWindowOnScreen(w, screens[screenIdx], ws);
                    if (!firstVisible && !userMinimized[id]) {
                        firstVisible = w;
                    }
                }
            }
        }
        tileScreen(screenIdx);
        if (focusTop && firstVisible) {
            setActiveWindow(firstVisible);
        }
    }

    function switchScreenTo(screenIdx, wsNum, triggerLaunch) {
        var screens = getLogicalScreens();
        if (screenIdx < 0 || screenIdx >= screens.length) return;
        if (wsNum < 1 || wsNum > maxWorkspaces()) return;

        var oldWs = getCurrentWs(screenIdx);
        lastFocusedScreenIdx = screenIdx;

        if (isGlobalModel() && screens.length >= 2) {
            var otherIdx = -1;
            for (var i = 0; i < screens.length; i++) {
                if (i !== screenIdx && getCurrentWs(i) === wsNum) {
                    otherIdx = i;
                    break;
                }
            }
            if (otherIdx !== -1 && oldWs !== wsNum) {
                var list = getWindowList();
                for (var j = 0; j < list.length; j++) {
                    var w = list[j];
                    if (isExcludedWindow(w)) continue;
                    var tag = windowTags[String(w.internalId)];
                    if (!tag) continue;
                    if (tag.ws === wsNum) {
                        tag.screenIdx = screenIdx;
                    } else if (tag.ws === oldWs) {
                        tag.screenIdx = otherIdx;
                    }
                }
                activeWsByScreen[screenIdx] = wsNum;
                activeWsByScreen[otherIdx] = oldWs;
                refreshScreen(otherIdx, false);
                refreshScreen(screenIdx, true);
                showOSD(
                    screens[screenIdx].label + " → [" + wsNum + "] " + wsName(wsNum) +
                    " (⇄ " + screens[otherIdx].label + " [" + oldWs + "])"
                );
                if (triggerLaunch !== false) {
                    notifyDaemonWorkspaceEntered(screens[screenIdx], wsNum);
                }
                reportStateToDaemon();
                return;
            }
        }

        if (oldWs !== wsNum) {
            notifyDaemonWorkspaceLeft(screens[screenIdx], oldWs);
        }

        activeWsByScreen[screenIdx] = wsNum;
        refreshScreen(screenIdx, true);

        var scr = screens[screenIdx];
        showOSD(scr.label + " → [" + wsNum + "] " + wsName(wsNum) + " (" + wsLayout(wsNum) + ")");
        if (triggerLaunch !== false) {
            notifyDaemonWorkspaceEntered(scr, wsNum);
        }
        reportStateToDaemon();
    }

    function focusWindowById(winId) {
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (String(w.internalId) === String(winId)) {
                var tag = windowTags[String(winId)];
                if (tag) {
                    userMinimized[String(winId)] = false;
                    switchScreenTo(tag.screenIdx, tag.ws, false);
                }
                setActiveWindow(w);
                reportStateToDaemon();
                return;
            }
        }
    }

    function moveWindowById(winId, targetScreenIdx, targetWs) {
        var screens = getLogicalScreens();
        targetScreenIdx = Math.max(0, Math.min(screens.length - 1, Number(targetScreenIdx)));
        targetWs = Math.max(1, Math.min(maxWorkspaces(), Number(targetWs)));

        if (isGlobalModel()) {
            var viewer = screenCurrentlyShowingWs(targetWs, screens);
            if (viewer !== -1) {
                targetScreenIdx = viewer;
            }
        }

        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (String(w.internalId) === String(winId)) {
                var oldTag = windowTags[String(winId)];
                var oldScreenIdx = oldTag ? oldTag.screenIdx : targetScreenIdx;
                windowTags[String(winId)] = { screenIdx: targetScreenIdx, ws: targetWs };
                placeWindowOnScreen(w, screens[targetScreenIdx], targetWs);
                var visible = (targetWs === getCurrentWs(targetScreenIdx));
                setWindowWorkspaceVisibility(w, visible);
                tileScreen(oldScreenIdx);
                tileScreen(targetScreenIdx);
                showOSD(String(w.resourceClass || "Vindue") + " → " + screens[targetScreenIdx].label + " [" + targetWs + "]");
                reportStateToDaemon();
                return;
            }
        }
    }

    function moveActiveWindowTo(targetWs) {
        var w = getActiveWindow();
        if (isExcludedWindow(w)) return;
        var screens = getLogicalScreens();
        var sIdx = detectScreenIdxOfWindow(w, screens);
        var tag = windowTags[String(w.internalId)];
        if (tag) sIdx = tag.screenIdx;
        moveWindowById(String(w.internalId), sIdx, targetWs);
    }

    function swapScreens() {
        var screens = getLogicalScreens();
        if (screens.length < 2) {
            showOSD("Only 1 screen detected — nothing to swap");
            return;
        }
        var aIdx = activeScreenIdx();
        var bIdx = (aIdx + 1) % screens.length;
        var wsA = getCurrentWs(aIdx);
        var wsB = getCurrentWs(bIdx);
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (isExcludedWindow(w)) continue;
            var tag = windowTags[String(w.internalId)];
            if (!tag) continue;
            if (tag.screenIdx === aIdx && tag.ws === wsA) {
                tag.screenIdx = bIdx;
            } else if (tag.screenIdx === bIdx && tag.ws === wsB) {
                tag.screenIdx = aIdx;
            }
        }
        activeWsByScreen[aIdx] = wsB;
        activeWsByScreen[bIdx] = wsA;
        refreshScreen(aIdx, false);
        refreshScreen(bIdx, false);
        showOSD(t("osd_swapped", "Swapped screens") + ": " + screens[aIdx].label + " [" + wsB + "] ⇄ " + screens[bIdx].label + " [" + wsA + "]");
        reportStateToDaemon();
    }

    function focusNextScreen() {
        var screens = getLogicalScreens();
        if (screens.length < 2) return;
        var nextIdx = (activeScreenIdx() + 1) % screens.length;
        lastFocusedScreenIdx = nextIdx;
        refreshScreen(nextIdx, true);
        showOSD("Fokus: " + screens[nextIdx].label + " [" + getCurrentWs(nextIdx) + "]");
        reportStateToDaemon();
    }

    function restoreAllWindows() {
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            var w = list[i];
            if (isPanelWindow(w) || isQuickSwitcherWindow(w)) continue;
            if (!w.normalWindow) continue;
            var id = String(w.internalId);
            userMinimized[id] = false;
            scriptHidden[id] = false;
            scriptTouchingMinimize[id] = true;
            try {
                try { w.skipTaskbar = false; } catch (e) {}
                try { w.skipSwitcher = false; } catch (e) {}
                w.minimized = false;
            } finally {
                scriptTouchingMinimize[id] = false;
            }
        }
        showOSD("Gendannede alle vinduer (taskbar + Alt+Tab nulstillet)");
        reportStateToDaemon();
    }

    function reapplyAllRules() {
        var list = getWindowList();
        for (var i = 0; i < list.length; i++) {
            tagAndApplyWindow(list[i], true, false);
        }
        var screens = getLogicalScreens();
        for (var s = 0; s < screens.length; s++) {
            refreshScreen(s, false);
        }
        reportStateToDaemon();
    }

    function applyConfigFromJson(jsonStr, reapply) {
        if (!jsonStr) return;
        try {
            var parsed = JSON.parse(String(jsonStr));
            if (parsed && typeof parsed === "object") {
                cfg = parsed;
            }
        } catch (e) {
            return;
        }
        var screens = getLogicalScreens();
        if (isGlobalModel() && screens.length >= 2) {
            var used = {};
            for (var u = 0; u < screens.length; u++) {
                var cur = getCurrentWs(u);
                if (used[cur]) {
                    for (var cand = 1; cand <= maxWorkspaces(); cand++) {
                        if (!used[cand]) {
                            activeWsByScreen[u] = cand;
                            cur = cand;
                            break;
                        }
                    }
                }
                used[cur] = true;
            }
        }
        positionAllPanelWindows();
        if (reapply) {
            reapplyAllRules();
        } else {
            for (var s = 0; s < screens.length; s++) {
                refreshScreen(s, false);
            }
            reportStateToDaemon();
        }
    }

    function pullConfigFromDaemon(reapply) {
        try {
            callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "GetConfig", function (jsonStr) {
                applyConfigFromJson(jsonStr, reapply);
            });
        } catch (e) {}
    }

    function setBarMode(mode) {
        barMode = String(mode || "full");
        positionAllPanelWindows();
        var screens = getLogicalScreens();
        for (var s = 0; s < screens.length; s++) {
            refreshScreen(s, false);
        }
        reportStateToDaemon();
    }

    function executeSingleCommand(cmd) {
        if (!cmd || !cmd.action) return;
        if (cmd.action === "switch") {
            switchScreenTo(Number(cmd.screen || 0), Number(cmd.ws || 1), cmd.launch !== false);
        } else if (cmd.action === "move_window") {
            moveWindowById(cmd.id, cmd.screen, cmd.ws);
        } else if (cmd.action === "focus_window") {
            focusWindowById(cmd.id);
        } else if (cmd.action === "swap_screens") {
            swapScreens();
        } else if (cmd.action === "focus_next_screen") {
            focusNextScreen();
        } else if (cmd.action === "cycle_layout") {
            cycleLayoutOnScreen(cmd.screen !== undefined ? Number(cmd.screen) : activeScreenIdx());
        } else if (cmd.action === "toggle_scratchpad") {
            toggleScratchpad();
        } else if (cmd.action === "set_bar_mode") {
            setBarMode(cmd.mode);
        } else if (cmd.action === "reload_config") {
            pullConfigFromDaemon(Boolean(cmd.reapply));
        } else if (cmd.action === "reapply_rules") {
            reapplyAllRules();
        } else if (cmd.action === "restore_all") {
            restoreAllWindows();
        } else if (cmd.action === "sync_state") {
            reportStateToDaemon();
        }
    }

    function processDaemonCommand() {
        try {
            callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "PopCommands", function (batchJson) {
                if (!batchJson) {
                    reportStateToDaemon();
                    return;
                }
                var batch = null;
                try { batch = JSON.parse(String(batchJson)); } catch (e) { return; }
                if (!Array.isArray(batch) || batch.length === 0) {
                    reportStateToDaemon();
                    return;
                }
                for (var i = 0; i < batch.length; i++) {
                    executeSingleCommand(batch[i]);
                }
            });
        } catch (e) {}
    }

    // --- Register global shortcuts ---
    for (var n = 1; n <= 9; n++) {
        (function (wsNum) {
            registerShortcut(
                "MonadSpaceSwitchWS" + wsNum,
                "MonadSpace: Switch active monitor to workspace " + wsNum,
                wsNum <= 4 ? ("Meta+Alt+" + wsNum) : "",
                function () { switchScreenTo(activeScreenIdx(), wsNum, true); }
            );
            registerShortcut(
                "MonadSpaceMoveWS" + wsNum,
                "MonadSpace: Move active window to workspace " + wsNum,
                wsNum <= 4 ? ("Meta+Alt+Shift+" + wsNum) : "",
                function () { moveActiveWindowTo(wsNum); }
            );
        })(n);
    }

    registerShortcut("MonadSpaceSwapScreens", "MonadSpace: Swap workspaces between monitors", "Meta+Alt+S", swapScreens);
    registerShortcut("MonadSpaceFocusNextScreen", "MonadSpace: Focus next monitor", "Meta+Alt+Tab", focusNextScreen);
    registerShortcut("MonadSpaceCycleLayout", "MonadSpace: Cycle layout (Tall / Monocle / Floating)", "Meta+Alt+Space", function () { cycleLayoutOnScreen(activeScreenIdx()); });
    registerShortcut("MonadSpaceToggleScratchpad", "MonadSpace: Toggle floating Scratchpad", "Meta+Alt+T", toggleScratchpad);
    registerShortcut("MonadSpaceQuickSwitcher", "MonadSpace: Open Quick-Switcher (Jump to window/WS)", "Meta+Alt+G", function () {
        try { callDBus(DAEMON_SVC, DAEMON_PATH, DAEMON_IFACE, "OpenQuickSwitcher"); } catch (e) {}
    });
    registerShortcut("MonadSpaceRestoreAll", "MonadSpace: Restore all hidden windows", "Meta+Alt+R", restoreAllWindows);
    registerShortcut("MonadSpaceProcessCommand", "MonadSpace: Process D-Bus daemon command", "", processDaemonCommand);

    // --- Window lifecycle listeners ---
    var addedSig = isPlasma6 ? workspace.windowAdded : workspace.clientAdded;
    var removedSig = isPlasma6 ? workspace.windowRemoved : workspace.clientRemoved;
    var activatedSig = isPlasma6 ? workspace.windowActivated : workspace.clientActivated;

    if (addedSig) {
        addedSig.connect(function (win) {
            if (isPanelWindow(win)) {
                positionPanelWindow(win);
                onDisplayLayoutChanged();
                return;
            }
            if (isQuickSwitcherWindow(win)) {
                positionQuickSwitcherWindow(win);
                return;
            }
            if (isScratchpadWindow(win)) {
                showScratchpadWindow(win);
                reportStateToDaemon();
                return;
            }
            tagAndApplyWindow(win, true, true);
            reportStateToDaemon();
        });
    }
    if (removedSig) {
        removedSig.connect(function (win) {
            if (!win) return;
            var wasPanel = isPanelWindow(win);
            if (isScratchpadWindow(win)) {
                scratchpadVisible = false;
                scratchpadWinId = "";
                scratchpadPid = 0;
                reportStateToDaemon();
                return;
            }
            var id = String(win.internalId);
            var tag = windowTags[id];
            delete windowTags[id];
            delete userMinimized[id];
            delete scriptHidden[id];
            delete scriptTouchingMinimize[id];
            delete wiredWindows[id];
            if (wasPanel) {
                onDisplayLayoutChanged();
                return;
            }
            if (tag) {
                tileScreen(tag.screenIdx);
            }
            reportStateToDaemon();
        });
    }
    if (activatedSig) {
        activatedSig.connect(function (win) {
            if (win && !isExcludedWindow(win)) {
                var tag = windowTags[String(win.internalId)];
                if (tag) {
                    lastFocusedScreenIdx = tag.screenIdx;
                }
            }
            reportStateToDaemon();
        });
    }

    function onDisplayLayoutChanged() {
        positionAllPanelWindows();
        var screens = getLogicalScreens();
        for (var s = 0; s < screens.length; s++) {
            refreshScreen(s, false);
        }
        reportStateToDaemon();
    }

    if (workspace.virtualScreenSizeChanged) {
        workspace.virtualScreenSizeChanged.connect(onDisplayLayoutChanged);
    }
    if (workspace.screensChanged) {
        workspace.screensChanged.connect(onDisplayLayoutChanged);
    }

    // --- Bootstrap ---
    var initScreens = getLogicalScreens();
    for (var s = 0; s < initScreens.length; s++) {
        activeWsByScreen[s] = Math.min(s + 1, maxWorkspaces());
    }
    positionAllPanelWindows();
    var initial = getWindowList();
    for (var k = 0; k < initial.length; k++) {
        tagAndApplyWindow(initial[k], true, false);
    }
    pullStringsFromDaemon();
    pullConfigFromDaemon(true);
    reportStateToDaemon();
})();
