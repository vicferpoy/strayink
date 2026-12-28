// One temporary script per explicitly requested capture. Do not collect window titles,
// geometry or identifiers. A lost exclusion poisons the session, even if later restored.
const pid = __PID__;
const service = "__BUS__";
const scriptName = "__SCRIPT__";
let safe = true;
let released = false;
let generation = 0;
const watched = new Map();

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
    if (!safe || released || w.pid !== pid || watched.has(w)) return;
    if (!ours(w) || typeof w.excludeFromCapture !== "boolean") {
        invalidate();
        return;
    }
    generation++;
    const changed = !w.excludeFromCapture;
    if (changed) w.excludeFromCapture = true;
    const check = function () {
        if (!protectedWindow(w)) invalidate();
    };
    check();
    watched.set(w, { changed, check });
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
    released = true;
    workspace.windowAdded.disconnect(protect);
    workspace.windowRemoved.disconnect(forget);
    workspace.screensChanged.disconnect(invalidate);
    workspace.windowList().forEach(function (w) {
        const entry = watched.get(w);
        forget(w);
        if (entry && entry.changed && ours(w)) w.excludeFromCapture = false;
    });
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
workspace.screensChanged.connect(invalidate);
workspace.windowRemoved.connect(forget);
workspace.windowAdded.connect(protect);
workspace.windowList().forEach(protect);
function confirm() {
    const windows = workspace.windowList().filter(w => w.pid === pid);
    safe = safe && windows.every(protectedWindow);
    const reported = safe;
    watchdog.start();
    callDBus(service, "/app/strayink", "app.strayink.Capture", "Confirm",
             reported, windows.length > 0, generation, function (again) {
        if (released) return;
        if (again && reported) {
            confirm();
        } else {
            release();
            callDBus(service, "/app/strayink", "app.strayink.Capture", "Released");
        }
    });
}
confirm();
