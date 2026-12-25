// Sizes are in points of the computer screen. src/ink.rs draws with the same ones.
const PEN_MIN_WIDTH = 1.5;
const PEN_PRESSURE_WIDTH = 7;
const SHAPE_WIDTH = 4;
const ARROW_HEAD = 22;

const PING_INTERVAL_MS = 250;
const PING_HISTORY = 20;
const CONNECTION_TIMEOUT_MS = 5000;
const RETRY_MS = 1000;
const NOTICE_MS = 3000;
const INVALID_TOKEN = 4401;
/** First byte of a binary message on /ink, as in src/server.rs. */
const COPY = 0;
const MAX_ZOOM = 8;
/** Pinches that end closer than this to the whole screen show the whole screen. */
const SNAP_ZOOM = 1.05;
/** Touches this soon after the pen was seen are taken for the palm of the hand holding it. */
const PALM_GRACE_MS = 500;
/** With more points than this in the drawing, a gesture moves the traced layer instead. */
const MAX_LIVE_POINTS = 5000;
const WHEEL_SETTLE_MS = 150;
/** Device pixels a picture pixel covers before it is drawn without smoothing. */
const SHARP_PIXELS = 4;

const byId = (id) => document.getElementById(id);
const stage = document.querySelector("main");
const canvas = byId("canvas");
const surround = getComputedStyle(document.documentElement).getPropertyValue("--background");

// ---- Drawing ---------------------------------------------------------------

// An opaque, desynchronized canvas skips the compositor, so the ink keeps up with the pen.
const visible = canvas.getContext("2d", { alpha: false, desynchronized: true });
/** The finished strokes, kept apart so a new screen frame never redraws them one by one. */
const finished = new OffscreenCanvas(1, 1).getContext("2d");
/** The computer's screen, updated piece by piece. */
const background = new OffscreenCanvas(1, 1).getContext("2d", { alpha: false });
/** Where frames are put together. A desynchronized canvas would show them half painted. */
const composed = new OffscreenCanvas(1, 1).getContext("2d", { alpha: false });

let screen = [16, 9];
let strokes = [];
let current = null;
/** Whether the computer shows the drawing too. */
let shownOnComputer = true;
let previewRequest = 0;

/** How far the screen is zoomed in, and the point of it at the middle of the canvas, 0..1. */
let view = { scale: 1, x: 0.5, y: 0.5 };
/** Where the whole screen falls on the canvas, in device pixels. Zoomed, it reaches beyond it. */
let area = { left: 0, top: 0, width: 1, height: 1 };
/** The `area` the finished strokes were traced for. */
let traced = area;

/** Draws a stroke, or only what the samples from `start` on add to a pen stroke. */
function trace(context, { tool, color, points }, start = 0, target = area) {
  if (!points.length) return;
  const toPixels = ([x, y]) => [target.left + x * target.width, target.top + y * target.height];
  const scale = target.width / screen[0];
  const [fromX, fromY] = toPixels(points[0]);
  const [toX, toY] = toPixels(points.at(-1));
  context.strokeStyle = `#${color.toString(16).padStart(6, "0")}`;
  context.lineWidth = SHAPE_WIDTH * scale;
  context.lineCap = context.lineJoin = "round";

  if (tool === "pen") {
    for (let index = start; index < points.length; index++) {
      context.lineWidth = (PEN_MIN_WIDTH + PEN_PRESSURE_WIDTH * points[index][2]) * scale;
      context.beginPath();
      context.moveTo(...toPixels(points[Math.max(index - 1, 0)]));
      context.lineTo(...toPixels(points[index]));
      context.stroke();
    }
    return;
  }
  context.beginPath();
  if (tool === "arrow") {
    const size = Math.min(ARROW_HEAD * scale, Math.hypot(toX - fromX, toY - fromY) / 2);
    const back = Math.atan2(toY - fromY, toX - fromX) + Math.PI;
    const barb = (angle) => [toX + size * Math.cos(angle), toY + size * Math.sin(angle)];
    context.moveTo(fromX, fromY);
    context.lineTo(toX, toY);
    context.moveTo(...barb(back - Math.PI / 6));
    context.lineTo(toX, toY);
    context.lineTo(...barb(back + Math.PI / 6));
  } else if (tool === "rectangle") {
    context.rect(fromX, fromY, toX - fromX, toY - fromY);
  } else {
    const [radiusX, radiusY] = [Math.abs(toX - fromX) / 2, Math.abs(toY - fromY) / 2];
    context.ellipse((fromX + toX) / 2, (fromY + toY) / 2, radiusX, radiusY, 0, 0, 2 * Math.PI);
  }
  context.stroke();
}

/** Keeps ink that runs over the edge of the screen off the bars around it. */
function onScreen(context, draw) {
  context.save();
  context.beginPath();
  context.rect(area.left, area.top, area.width, area.height);
  context.clip();
  draw();
  context.restore();
}

/** Draws the part of the computer's screen that is in view, from the picture's own pixels. */
function drawScreen() {
  const { width, height } = background.canvas;
  const [perX, perY] = [area.width / width, area.height / height];
  // Whole picture pixels, so the picture doesn't wobble while it is panned.
  const left = Math.max(Math.floor(-area.left / perX), 0);
  const top = Math.max(Math.floor(-area.top / perY), 0);
  const right = Math.min(Math.ceil((canvas.width - area.left) / perX), width);
  const bottom = Math.min(Math.ceil((canvas.height - area.top) / perY), height);
  if (right <= left || bottom <= top) return;
  // Smoothing keeps small text readable when reducing and at small enlargements. Once a picture
  // pixel covers several device pixels it only blurs. The good smoothing is slow: it is only worth
  // it to reduce, and a moving view waits for it until it stops.
  composed.imageSmoothingEnabled = perX < SHARP_PIXELS;
  composed.imageSmoothingQuality = perX < 1 && !moving ? "high" : "low";
  composed.drawImage(
    background.canvas,
    left, top, right - left, bottom - top,
    area.left + left * perX, area.top + top * perY, (right - left) * perX, (bottom - top) * perY,
  );
}

function present() {
  composed.fillStyle = surround;
  composed.fillRect(0, 0, canvas.width, canvas.height);
  drawScreen();
  // During a gesture the finished strokes may still be those of an earlier view.
  const ratio = area.width / traced.width;
  composed.drawImage(
    finished.canvas,
    area.left - traced.left * ratio, area.top - traced.top * ratio,
    canvas.width * ratio, canvas.height * ratio,
  );
  if (current) onScreen(composed, () => trace(composed, current));
  visible.drawImage(composed.canvas, 0, 0);
}

function redraw() {
  finished.clearRect(0, 0, canvas.width, canvas.height);
  onScreen(finished, () => {
    for (const stroke of strokes) trace(finished, stroke);
  });
  traced = area;
  present();
}

function fit() {
  // Without a size there is nothing to draw, and the view would be lost to divisions by zero.
  if (!stage.clientWidth || !stage.clientHeight) return;
  for (const surface of [canvas, finished.canvas, composed.canvas]) {
    surface.width = Math.round(stage.clientWidth * devicePixelRatio);
    surface.height = Math.round(stage.clientHeight * devicePixelRatio);
  }
  setView(view);
  redraw();
}

// ---- View ------------------------------------------------------------------

/** Changes what is in view, as far as the screen can't be lost, without drawing it. */
function setView({ scale, x, y }) {
  scale = Math.min(Math.max(scale, 1), MAX_ZOOM);
  const fitted = Math.min(canvas.width / screen[0], canvas.height / screen[1]) * scale;
  // Whole pixels, so a picture that fits the canvas exactly is not resampled.
  const [width, height] = screen.map((side) => Math.round(side * fitted));
  // A side that fits stays centered; a longer one can't leave a gap at either end.
  const limit = (center, shown, size) => {
    const half = Math.min(shown / size, 1) / 2;
    return Math.min(Math.max(center, half), 1 - half);
  };
  view = { scale, x: limit(x, canvas.width, width), y: limit(y, canvas.height, height) };
  area = {
    left: Math.round(canvas.width / 2 - view.x * width),
    top: Math.round(canvas.height / 2 - view.y * height),
    width,
    height,
  };
  byId("zoom").hidden = view.scale === 1;
  byId("zoom").textContent = `${Math.round(view.scale * 100)}%`;
}

let viewRequest = 0;
/** Whether the view is moving under the fingers or the wheel. */
let moving = false;
let settleTimer = 0;

/** Draws the view on the next frame, however often it changed until then. */
function move(next) {
  setView(next);
  moving = true;
  viewRequest ||= requestAnimationFrame(() => {
    viewRequest = 0;
    const points = strokes.reduce((total, stroke) => total + stroke.points.length, 0);
    if (points > MAX_LIVE_POINTS) present();
    else redraw();
  });
}

/** Ends a gesture: whatever was moved along is traced again where it now is. */
function settle() {
  clearTimeout(settleTimer);
  if (!moving) return;
  moving = false;
  cancelAnimationFrame(viewRequest);
  viewRequest = 0;
  redraw();
}

function showAll() {
  move({ scale: 1, x: 0.5, y: 0.5 });
  settle();
}

/** A client position in device pixels of the canvas. */
function onCanvas({ clientX, clientY }) {
  const box = canvas.getBoundingClientRect();
  return [
    (clientX - box.left) * (canvas.width / box.width),
    (clientY - box.top) * (canvas.height / box.height),
  ];
}

/** Zooms to `scale` keeping the point of the screen `anchor` under `[x, y]` of the canvas. */
function zoomAround(anchor, [x, y], scale) {
  scale = Math.min(Math.max(scale, 1), MAX_ZOOM);
  const fitted = Math.min(canvas.width / screen[0], canvas.height / screen[1]) * scale;
  move({
    scale,
    x: anchor[0] + (canvas.width / 2 - x) / (screen[0] * fitted),
    y: anchor[1] + (canvas.height / 2 - y) / (screen[1] * fitted),
  });
}

/** The point of the screen at `[x, y]` of the canvas. */
const onArea = ([x, y]) => [(x - area.left) / area.width, (y - area.top) / area.height];

// ---- Commands --------------------------------------------------------------

/** Changes the drawing. Follows the same rules as `Ink::apply` in src/ink.rs. */
function apply(command) {
  switch (command.type) {
    case "begin":
      finishCurrent();
      current = { tool: command.tool, color: command.color, points: [] };
      break;
    case "points":
      if (current) extendCurrent(command.points);
      break;
    case "end":
      finishCurrent();
      break;
    case "undo":
      finishCurrent();
      strokes.pop();
      redraw();
      break;
    case "clear":
      strokes = [];
      current = null;
      redraw();
      break;
    case "visibility":
      shownOnComputer = command.visible;
      byId("hide").ariaPressed = String(!shownOnComputer);
      byId("hidden-state").hidden = shownOnComputer;
      // A notice would cover the label and may say the opposite of it.
      if (!shownOnComputer) notify("");
      break;
    case "screen":
      // `null` while nothing is shared: the view keeps the size it had.
      if (command.screen) {
        screen = command.screen;
        fit();
      }
      break;
  }
  for (const id of ["undo", "clear"]) byId(id).ariaDisabled = String(!strokes.length && !current);
}

function extendCurrent(samples) {
  const start = current.points.length;
  current.points.push(...samples);
  if (current.tool === "pen") {
    onScreen(visible, () => trace(visible, current, start));
  } else {
    current.points = [current.points[0], current.points.at(-1)].slice(0, current.points.length);
    previewRequest ||= requestAnimationFrame(() => {
      previewRequest = 0;
      present();
    });
  }
}

function finishCurrent() {
  const stroke = current;
  current = null;
  if (!stroke) return;
  // A shape needs two corners; a tap with one draws nothing.
  if (stroke.points.length >= (stroke.tool === "pen" ? 1 : 2)) {
    strokes.push(stroke);
    // A layer left behind by a gesture is traced again where the view is now.
    if (traced !== area) redraw();
    else onScreen(finished, () => trace(finished, stroke));
  }
  present();
}

/** Changes the drawing here and on the computer. */
function issue(command) {
  apply(command);
  send(command);
}

/** Sends the computer the drawing as a picture of the screen's size, to put on top of the screen. */
async function sendDrawing(action) {
  const { width, height } = background.canvas;
  const drawing = new OffscreenCanvas(width, height).getContext("2d");
  const target = { left: 0, top: 0, width, height };
  for (const stroke of current ? [...strokes, current] : strokes) trace(drawing, stroke, 0, target);
  const png = await drawing.canvas.convertToBlob();
  socket?.send(new Blob([Uint8Array.of(action), png]));
}

// ---- Pen input -------------------------------------------------------------

let tool = "pen";
let color = 0xe5484d;

const clamp = (value) => Math.min(Math.max(value, 0), 1);
// Fingers never draw, so a resting palm is harmless.
const isPen = (event) => event.pointerType !== "touch";

function toSample(event) {
  const [x, y] = onArea(onCanvas(event));
  return [clamp(x), clamp(y), event.pressure];
}

/** Whether the pointer is over the screen and not over the bars around it. */
function isOnScreen(event) {
  return onArea(onCanvas(event)).every((side) => side >= 0 && side <= 1);
}

canvas.addEventListener("pointerdown", (event) => {
  if (!isPen(event) || !socket) return;
  dropTouches();
  if (!isOnScreen(event)) return;
  canvas.setPointerCapture(event.pointerId);
  send({ type: "hover", at: null });
  issue({ type: "begin", tool, color });
  issue({ type: "points", points: [toSample(event)] });
});

// `pointerrawupdate` skips the wait for the next frame, but only exists in secure contexts.
const moveEvent = "onpointerrawupdate" in window ? "pointerrawupdate" : "pointermove";
canvas.addEventListener(moveEvent, (event) => {
  if (!isPen(event)) return;
  if (current) {
    const coalesced = event.getCoalescedEvents?.() ?? [];
    issue({ type: "points", points: (coalesced.length ? coalesced : [event]).map(toSample) });
  } else {
    send({ type: "hover", at: isOnScreen(event) ? toSample(event).slice(0, 2) : null });
  }
});

for (const type of ["pointerup", "pointercancel"]) {
  canvas.addEventListener(type, (event) => {
    if (isPen(event) && current) issue({ type: "end" });
  });
}
canvas.addEventListener("pointerleave", (event) => {
  if (isPen(event)) send({ type: "hover", at: null });
});
// The S Pen side button opens a context menu.
canvas.addEventListener("contextmenu", (event) => event.preventDefault());

// ---- Zoom gestures ---------------------------------------------------------

/** The fingers that may move the view, by pointer id, in device pixels of the canvas. */
const touches = new Map();
/** The distance, zoom and point of the screen the two fingers of a pinch started from. */
let pinch = null;
/** The view before the fingers moved it. */
let untouched = view;
let penTouching = false;
let penSeen = -Infinity;

/** The distance between the first two fingers and the point halfway. */
function span() {
  const [a, b] = touches.values();
  return [Math.hypot(a[0] - b[0], a[1] - b[1]) || 1, [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2]];
}

/** Starts the pinch over from the fingers there are now, so adding or lifting one never jumps. */
function grip() {
  if (touches.size < 2) {
    pinch = null;
    return;
  }
  const [distance, middle] = span();
  pinch = { distance, scale: view.scale, anchor: onArea(middle) };
}

function release() {
  if (moving && view.scale < SNAP_ZOOM) setView({ scale: 1, x: 0.5, y: 0.5 });
  settle();
}

function dropTouches() {
  touches.clear();
  pinch = null;
  release();
}

// The pen counts wherever it is, also over the toolbar. Boundary events don't: browsers make them up
// when the page changes under a pointer that stays still.
for (const type of ["pointerdown", "pointermove", "pointerup", "pointercancel"]) {
  addEventListener(type, (event) => {
    // A mouse isn't held in the hand that touches the screen.
    if (event.pointerType !== "pen") return;
    penSeen = performance.now();
    if (type === "pointerdown") penTouching = true;
    else if (type === "pointerup" || type === "pointercancel") penTouching = false;
    // A pen coming near while fingers move the view means they were the palm.
    if (!touches.size) return;
    if (moving) setView(untouched);
    dropTouches();
  }, true);
}

// Whether a touch counts is decided as it lands, so a palm never turns into a finger later.
canvas.addEventListener("pointerdown", (event) => {
  if (isPen(event) || !socket || penTouching || performance.now() - penSeen < PALM_GRACE_MS) return;
  if (!moving) untouched = view;
  touches.set(event.pointerId, onCanvas(event));
  grip();
});
canvas.addEventListener("pointermove", (event) => {
  if (!touches.has(event.pointerId)) return;
  touches.set(event.pointerId, onCanvas(event));
  if (!pinch) return;
  const [distance, middle] = span();
  zoomAround(pinch.anchor, middle, (pinch.scale * distance) / pinch.distance);
});
for (const type of ["pointerup", "pointercancel"]) {
  canvas.addEventListener(type, (event) => {
    if (!touches.delete(event.pointerId)) return;
    grip();
    if (!pinch) release();
  });
}

// Browsers report a trackpad pinch as the wheel with Ctrl held.
canvas.addEventListener("wheel", (event) => {
  if (!event.ctrlKey) return;
  event.preventDefault();
  // One notch of a mouse wheel reports far more than a step of a trackpad.
  const delta = Math.min(Math.max(event.deltaY, -25), 25);
  let scale = view.scale * Math.exp(-delta / 100);
  if (delta > 0 && scale < SNAP_ZOOM) scale = 1;
  const at = onCanvas(event);
  zoomAround(onArea(at), at, scale);
  clearTimeout(settleTimer);
  settleTimer = setTimeout(settle, WHEEL_SETTLE_MS);
}, { passive: false });

// ---- Toolbar ---------------------------------------------------------------

/** Makes `buttons` mutually exclusive and calls `select` with the one pressed. */
function choice(buttons, select) {
  for (const button of buttons) {
    button.addEventListener("click", () => {
      for (const other of buttons) other.ariaPressed = String(other === button);
      select(button);
    });
  }
}

choice(document.querySelectorAll("[data-tool]"), (button) => (tool = button.dataset.tool));

const swatches = document.querySelectorAll("[data-color]");
for (const swatch of swatches) swatch.style.setProperty("--swatch", swatch.dataset.color);
choice(swatches, (button) => {
  color = parseInt(button.dataset.color.slice(1), 16);
  document.documentElement.style.setProperty("--ink", button.dataset.color);
});

for (const type of ["undo", "clear"]) {
  byId(type).addEventListener("click", ({ currentTarget }) => {
    if (currentTarget.ariaDisabled !== "true") issue({ type });
  });
}
byId("copy").addEventListener("click", () => sendDrawing(COPY));
byId("hide").addEventListener("click", () => {
  issue({ type: "visibility", visible: !shownOnComputer });
  if (shownOnComputer) notify("Shown on computer");
});
byId("zoom").addEventListener("click", showAll);

byId("fullscreen").hidden = !document.fullscreenEnabled;
byId("fullscreen").addEventListener("click", () => {
  if (document.fullscreenElement) document.exitFullscreen();
  else document.documentElement.requestFullscreen();
});
document.addEventListener("fullscreenchange", () => {
  byId("fullscreen").ariaPressed = String(Boolean(document.fullscreenElement));
});

// Browsers without `focusgroup` need a script to make the toolbar a single tab stop.
if (!("focusGroup" in HTMLElement.prototype)) {
  const toolbar = byId("toolbar");
  const buttons = [...toolbar.querySelectorAll("button:not([hidden])")];
  const makeTabStop = (stop) => {
    for (const button of buttons) button.tabIndex = button === stop ? 0 : -1;
  };
  makeTabStop(buttons[0]);
  toolbar.addEventListener("focusin", ({ target }) => makeTabStop(target));
  toolbar.addEventListener("keydown", (event) => {
    const index = buttons.indexOf(event.target);
    const next = { ArrowRight: index + 1, ArrowLeft: index - 1, Home: 0, End: -1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    buttons.at(next % buttons.length).focus();
  });
}

let noticeTimer = 0;
function notify(text) {
  byId("notice").textContent = text;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (byId("notice").textContent = ""), NOTICE_MS);
}

// ---- Connection ------------------------------------------------------------

/** The socket that carries the drawing, or `null` while there is no connection. */
let socket = null;

function send(message) {
  socket?.send(JSON.stringify(message));
}

function setState(state, title = "", detail = "") {
  document.body.dataset.state = state;
  const heading = Object.assign(document.createElement("strong"), { textContent: title });
  const text = Object.assign(document.createElement("span"), { textContent: detail });
  byId("message").replaceChildren(...(title ? [heading, text] : []));
}

function connect() {
  const session = new AbortController();
  const sockets = [];

  function open(path, onMessage) {
    const opened = new WebSocket(`ws://${location.host}/${path}`);
    const { signal } = session;
    opened.binaryType = "arraybuffer";
    sockets.push(opened);
    opened.addEventListener("open", () => {
      opened.send(JSON.stringify({ type: "hello", token: location.hash.slice(1) }));
    }, { signal });
    opened.addEventListener("message", ({ data }) => onMessage(opened, data), { signal });
    opened.addEventListener("close", ({ code }) => {
      if (path === "ink" || opened === pictures) end(code);
    }, { signal });
    return opened;
  }

  /** The socket that brings the pictures, open only while something is shared. */
  let pictures = null;

  /** Takes what the computer shares now: something of `size` points, or nothing if `null`. */
  function share(size) {
    apply({ type: "screen", screen: size });
    if (size) {
      setState("ready");
      pictures ??= open("screen", showChange);
      return;
    }
    // A new socket starts with a whole picture, so nothing of this one has to be kept.
    const dropped = pictures;
    pictures = null;
    dropped?.close();
    background.reset();
    setState("idle", "Nothing is being shared", "Choose what to share on your computer.");
  }

  function end(code) {
    session.abort();
    for (const opened of sockets) opened.close();
    socket = null;
    if (code === INVALID_TOKEN) {
      setState("expired", "This code has expired", "Scan the one Inkpane shows on your computer now.");
    } else {
      setState("connecting", "Reconnecting…", "Check that Inkpane is open on your computer.");
      setTimeout(connect, RETRY_MS);
    }
  }

  const roundTrips = [];
  let lastReply = 0;

  function ping() {
    // A lost network doesn't close the socket by itself.
    if (performance.now() - lastReply > CONNECTION_TIMEOUT_MS) end();
    else send({ type: "ping", sent: performance.now() });
  }

  open("ink", (opened, data) => {
    const message = JSON.parse(data);
    lastReply = performance.now();
    switch (message.type) {
      case "ready": {
        socket = opened;
        ({ strokes } = message);
        current = null;
        apply({ type: "end" });
        apply({ type: "visibility", visible: message.visible });
        share(message.screen);
        // Frequent pings also keep the tablet's Wi-Fi radio out of power saving.
        const pings = setInterval(ping, PING_INTERVAL_MS);
        session.signal.addEventListener("abort", () => clearInterval(pings));
        break;
      }
      case "pong": {
        roundTrips.push(performance.now() - message.sent);
        if (roundTrips.length > PING_HISTORY) roundTrips.shift();
        const median = roundTrips.toSorted((a, b) => a - b)[Math.floor(roundTrips.length / 2)];
        byId("latency").textContent = `${Math.ceil(median)} ms`;
        break;
      }
      case "copied":
        notify(message.ok ? "Copied to computer" : "Couldn't copy");
        break;
      case "clear":
        // The computer may have received the start of this stroke after it cleared.
        if (current) send(message);
        apply(message);
        break;
      case "screen":
        // What was under the pen and the fingers is not there any more, so their gestures end.
        if (current) issue({ type: "end" });
        dropTouches();
        share(message.screen);
        break;
      default:
        apply(message);
    }
  });
}

/** Shows a change of the screen. `Picture::changes_since` in src/screen.rs writes the message. */
async function showChange(opened, data) {
  const [width, height, left, top] = new Uint16Array(data, 0, 4);
  const change = await createImageBitmap(new Blob([data.slice(8)], { type: "image/jpeg" }));
  // Sharing stopped while it was being decoded.
  if (opened.readyState !== WebSocket.OPEN) return;
  const { canvas: surface } = background;
  if (surface.width !== width || surface.height !== height) Object.assign(surface, { width, height });
  background.drawImage(change, left, top);
  change.close();
  present();
  opened.send("shown");
}

async function keepAwake() {
  if (document.visibilityState === "visible") await navigator.wakeLock?.request("screen");
}

new ResizeObserver(fit).observe(stage);
// Opening a new pairing code in the same tab only changes the hash.
addEventListener("hashchange", () => location.reload());
document.addEventListener("visibilitychange", keepAwake);
keepAwake();
setState("connecting", "Connecting…", "Looking for your computer.");
connect();
