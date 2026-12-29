// One temporary script per explicitly requested capture. Do not collect window titles,
// geometry or identifiers. A lost exclusion poisons the session, even if later restored.
const pid = __PID__;
const service = "__BUS__";
const scriptName = "__SCRIPT__";
let safe = true;
let released = false;
let generation = 0;
const watched = new Map();
// Odd while any window or effect can show thumbnails. Record the opening
// edge immediately, even for a popup destroyed before the next reply.
const previews = new Set();
const previewEffects = ["overview", "tileseditor", "cube", "windowview", "thumbnailaside", "highlightwindow",
                        "desktopgrid", "presentwindows", "coverswitch", "flipswitch"];
let previewRevision = 0;

function setBlocked(blocked) {
    if (blocked !== (previewRevision % 2 !== 0)) previewRevision++;
}
function showsPreviews(w) {
    const name = w.resourceClass;
    if (name === "org.freedesktop.impl.portal.desktop.kde") return true;
    if (name === "org.kde.plasmashell" || name === "plasmashell") {
        return w.tooltip || w.popupWindow || w.appletPopup;
    }
    return w.pid === -1 && !name && w.popupWindow;
}
function ours(w) {
    return w.pid === pid && (w.resourceClass === "app.strayink" || w.resourceClass === "strayink");
}
function protectedWindow(w) {
    return ours(w) && w.excludeFromCapture === true;
}
function invalidate() {
    safe = false;
}
function protect(w) {
    if (!safe || released) return;
    if (w.pid !== pid && showsPreviews(w)) {
        previews.add(w);
        setBlocked(true);
        return;
    }
    if (w.pid !== pid || watched.has(w)) return;
    if (!ours(w) || typeof w.excludeFromCapture !== "boolean") {
        invalidate();
        return;
    }
    generation++;
    const changed = !w.excludeFromCapture;
    const check = function () {
        if (!protectedWindow(w)) invalidate();
    };
    watched.set(w, { changed, check });
    if (changed) w.excludeFromCapture = true;
    check();
    w.excludeFromCaptureChanged.connect(check);
    w.windowClassChanged.connect(check);
}
function forget(w) {
    const entry = watched.get(w);
    if (!entry) return;
    w.excludeFromCaptureChanged.disconnect(entry.check);
    w.windowClassChanged.disconnect(entry.check);
    watched.delete(w);
}
function release() {
    if (released) return;
    invalidate();
    // Unloading disconnects signals. Restoration must also work if setup
    // stopped halfway through connecting them.
    workspace.windowList().forEach(function (w) {
        const entry = watched.get(w);
        if (entry && entry.changed && ours(w)) w.excludeFromCapture = false;
    });
    watched.clear();
    released = true;
}

// KWin never calls the reply handler if the recipient dies. Only query the bus when
// confirmations stop, using the unique name of this capture rather than a reusable PID.
const watchdog = new QTimer();
watchdog.interval = 2000;
watchdog.timeout.connect(function () {
    invalidate();
    callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
             "NameHasOwner", service, function (owned) {
        if (owned !== false) return;
        release();
        callDBus("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", scriptName);
    });
});
function confirm() {
    watchdog.start();
    callDBus("org.kde.KWin", "/Effects", "org.freedesktop.DBus.Properties", "Get",
             "org.kde.kwin.Effects", "activeEffects", report);
}
function report(effects) {
    if (released) return;
    // KWin returns a Qt list, not a JavaScript Array.
    if (!effects || typeof effects !== "object" || !Number.isInteger(effects.length)
        || effects.length < 0 || typeof effects.indexOf !== "function") {
        invalidate();
    }
    const windows = workspace.windowList().filter(w => w.pid === pid);
    safe = safe && windows.every(protectedWindow);
    // windowRemoved precedes the closing animation. The QJS wrapper loses
    // its properties only when KWin destroys the window.
    for (const w of previews) {
        if (typeof w.deleted !== "boolean") previews.delete(w);
    }
    if (safe) setBlocked(previews.size > 0 || previewEffects.some(name => effects.indexOf(name) >= 0));
    const reported = safe;
    callDBus(service, "/app/strayink", "app.strayink.Capture", "Confirm",
             reported, windows.length > 0, generation, previewRevision, function (again) {
        if (released) return;
        if (again && reported) {
            confirm();
        } else {
            release();
            callDBus(service, "/app/strayink", "app.strayink.Capture", "Released");
        }
    });
}
// Arm only after the watchdog can recover from a lost reply or failed setup.
watchdog.start();
callDBus(service, "/app/strayink", "app.strayink.Capture", "Arm", function (armed) {
    if (armed !== true || released || !safe) return;
    workspace.screensChanged.connect(invalidate);
    workspace.windowRemoved.connect(forget);
    workspace.windowAdded.connect(protect);
    workspace.windowList().forEach(protect);
    confirm();
});
