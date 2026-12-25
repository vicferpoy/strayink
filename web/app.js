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

const byId = (id) => document.getElementById(id);
const stage = document.querySelector("main");
const canvas = byId("canvas");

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

/** Draws a stroke, or only what the samples from `start` on add to a pen stroke, at any size. */
function trace(context, { tool, color, points }, start = 0) {
  if (!points.length) return;
  const { width, height } = context.canvas;
  const scale = width / screen[0];
  const toPixels = ([x, y]) => [x * width, y * height];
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

function present() {
  const { width, height } = canvas;
  composed.drawImage(background.canvas, 0, 0, width, height);
  composed.drawImage(finished.canvas, 0, 0);
  if (current) trace(composed, current);
  visible.drawImage(composed.canvas, 0, 0);
}

function redraw() {
  finished.clearRect(0, 0, canvas.width, canvas.height);
  for (const stroke of strokes) trace(finished, stroke);
  present();
}

function fit() {
  const scale = Math.min(stage.clientWidth / screen[0], stage.clientHeight / screen[1]);
  const [width, height] = screen.map((side) => side * scale);
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  for (const surface of [canvas, finished.canvas, composed.canvas]) {
    surface.width = Math.round(width * devicePixelRatio);
    surface.height = Math.round(height * devicePixelRatio);
  }
  composed.imageSmoothingQuality = "high";
  redraw();
}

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
  }
  for (const id of ["undo", "clear"]) byId(id).ariaDisabled = String(!strokes.length && !current);
}

function extendCurrent(samples) {
  const start = current.points.length;
  current.points.push(...samples);
  if (current.tool === "pen") {
    trace(visible, current, start);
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
    trace(finished, stroke);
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
  for (const stroke of current ? [...strokes, current] : strokes) trace(drawing, stroke);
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
  const box = canvas.getBoundingClientRect();
  return [
    clamp((event.clientX - box.left) / box.width),
    clamp((event.clientY - box.top) / box.height),
    event.pressure,
  ];
}

canvas.addEventListener("pointerdown", (event) => {
  if (!isPen(event) || !socket) return;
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
    send({ type: "hover", at: toSample(event).slice(0, 2) });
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
    opened.addEventListener("close", ({ code }) => end(code), { signal });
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
        ({ screen, strokes } = message);
        current = null;
        apply({ type: "end" });
        apply({ type: "visibility", visible: message.visible });
        fit();
        setState("ready");
        open("screen", showChange);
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
      default:
        apply(message);
    }
  });
}

/** Shows a change of the screen. `Picture::changes_since` in src/screen.rs writes the message. */
async function showChange(opened, data) {
  const [width, height, left, top] = new Uint16Array(data, 0, 4);
  const change = await createImageBitmap(new Blob([data.slice(8)], { type: "image/jpeg" }));
  const { canvas: surface } = background;
  if (surface.width !== width || surface.height !== height) Object.assign(surface, { width, height });
  background.drawImage(change, left, top);
  change.close();
  present();
  if (opened.readyState === WebSocket.OPEN) opened.send("shown");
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
