import { appendable, bounds, changed, draws, forget, hits, isBrush, layOut, paint, reaches, textFont } from "./ink.js";
import { dragSelection, enclosed, exchange, fitEdits, frame, grouped, noteEdit, outline, pick } from "./selection.js";
import { createToolbar } from "./toolbar.js";
import { tooLong } from "./text.js";

const PING_INTERVAL_MS = 250;
const PING_HISTORY = 20;
const CONNECTION_TIMEOUT_MS = 5000;
const RETRY_MS = 1000;
const ENCODE_TIMEOUT_MS = 15000;
const INVALID_TOKEN = 4401;
/** The computer's app quit: there is nothing to reconnect to. */
const APP_CLOSED = 4001;
/** First byte of a binary message on /ink, as in src/server.rs. */
const COPY = 0;
const SNAPSHOT = 1;
const FROZEN = 2;
const MAX_ZOOM = 8;
/** Pinches that end closer than this to the whole screen show the whole screen. */
const SNAP_ZOOM = 1.05;
/** Touches this soon after the pen was seen are taken for the palm of the hand holding it. */
const PALM_GRACE_MS = 500;
/** Where the page remembers that this device has a pen: "finger" if a finger is to draw all the same. */
const PEN_DEVICE = "strayink.pen";
/** A finger's stroke shows once it has gone this far, or lifted: a pinch that starts leaves no mark. */
const FINGER_SLOP_PX = 8;
/** A finger that stays this long rests on the picture, and places no note when it lifts. */
const TAP_MS = 500;
/**
 * A second finger turns a stroke into a pinch while the stroke is younger than this or has gone less
 * far than this. Past both, it was meant: a hand that rests or a thumb that strays must not take it.
 * Time alone would lose a long line drawn quickly, and distance alone would leave no way to zoom after
 * resting one finger.
 */
const PINCH_MS = 300;
const PINCH_PX = 24;
/** Size of what shows above a finger, the space between them, and how much it magnifies. */
const SAMPLE_PX = 66;
const LOUPE_PX = 96;
const LOUPE_GAP = 40;
const LOUPE_ZOOM = 2;
/** With more points than this in the drawing, a gesture moves the traced layer instead. */
const MAX_LIVE_POINTS = 5000;
const WHEEL_SETTLE_MS = 150;
/** Holding the end of a shape still this long, this far from where it started, constrains it. */
const HOLD_MS = 350;
const HOLD_ARM_PX = 12;
/** How far the pen may tremble and still count as resting. */
const TREMBLE_PX = 4;
/** How far a held pen moves to leave the constraint. */
const HOLD_RELEASE_PX = 9;
/** The shapes that become a square or a circle, and those that turn in steps of 45°. */
const EVEN_SHAPES = ["rectangle", "rounded", "ellipse"];
const CONSTRAINABLE = [...EVEN_SHAPES, "line", "arrow", "doublearrow"];
/** Device pixels a picture pixel covers before it is drawn without smoothing. */
const SHARP_PIXELS = 4;
/** Picture pixels beyond a change whose look on the canvas it can affect. */
const SMOOTHING_REACH = 4;
/** Space left between the dock and the picture it is parked above, in CSS pixels. */
const PARK_GAP = 25;

const byId = (id) => document.getElementById(id);
const stage = document.querySelector("main");
const dock = byId("dock");
const portrait = matchMedia("(orientation: portrait)");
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
/** The stroke being drawn, on a layer of its own, so that a frame copies it instead of tracing it. */
const live = new OffscreenCanvas(1, 1).getContext("2d");

let screen = [16, 9];
/** The live size to return to when this device resumes, or null while watching live. */
let frozen = null;
let hasPicture = false;
/** The host's history in arrival order, and the same drawing with our unacknowledged gestures. */
let shared = { strokes: [], undo: [], redo: [] };
let drawing = shared;
const pending = [];
let shareId = 0;
let selected = [];
let handles = null;
let lastTap = null;
let editing = null;
const unit = () => devicePixelRatio * screen[0] / area.width;
/** Active pens stack in connection order, as in Layers. The top one can draw straight onto live. */
let current = null;
let myPen;
const peers = new Map();
const showPeers = () => peers.size && !pending.some((command) => command.type === "clear");
function activePens() {
  if (!showPeers()) return current ? [current] : [];
  const pens = [...peers];
  if (current) pens.push([myPen, current]);
  return pens.sort(([a], [b]) => a - b).map(([, stroke]) => stroke);
}
const primary = () => peers.size ? activePens().at(-1) ?? null : current;
/** Whether the computer shows the drawing too. */
let shownOnComputer = true;
let confirmedVisibility = true;
/** The socket that carries the drawing, or `null` while there is no connection. */
let socket = null;
/** Median round trip to the computer in milliseconds, once it is known. */
let latency = null;
/** What the pen, the mouse or the drawing finger that is down is doing: drawing, erasing or sampling. */
let pen = null;
let previewRequest = 0;
/** Whether recording the computer's screen keeps failing. */
let stalled = false;
/** How many snapshots the computer has taken since it started. */
let snapshots = 0;
/** Whether a snapshot awaits its answer. */
let taking = false;

/** How far the screen is zoomed in, and the point of it at the middle of the canvas, 0..1. */
let view = { scale: 1, x: 0.5, y: 0.5 };
/** Where the whole screen falls on the canvas, in device pixels. Zoomed, it reaches beyond it. */
let area = { left: 0, top: 0, width: 1, height: 1 };
/**
 * Cached client box of `canvas`, so pointer events don't force layout. `fit()` refreshes it, and
 * turning the device drops it.
 */
let canvasBox = null;
/** How far above the middle of the canvas a screen that fits rests, in device pixels. */
let lift = 0;
/** The `area` the finished strokes were traced for. */
let traced = area;
/** What `live` holds: a stroke, how many of its samples, and the `area` they were traced for. */
let sketched = { stroke: null, samples: 0, area };
let localStrokeId = null;
// Recover once for the first addition, and again for local input if a peer went first.
let recoverStroke = "any";
/** Dirty device-pixel rect `[left, top, right, bottom]` painted onto `live`, or `null` when clean. */
let liveClear = null;

/** Where `paint` puts a stroke on the canvas. */
const target = () => ({ ...area, screen });

/** The finished strokes, without those the eraser has touched and not yet removed. */
function shown() {
  const { strokes } = drawing;
  if (pen?.erased) return strokes.filter(({ id }) => !pen.erased.has(id));
  if (pen?.preview) return strokes.map((s) => pen.preview.get(s) ?? s);
  return strokes;
}

/** Keeps what `draw` paints inside some pixels, given as `[left, top, width, height]`. */
function within(context, part, draw) {
  context.save();
  context.beginPath();
  context.rect(...part);
  context.clip();
  draw();
  context.restore();
}

/** Keeps ink that runs over the edge of the screen off the bars around it. */
const onScreen = (context, draw) => within(context, [area.left, area.top, area.width, area.height], draw);

/** The pixels of the canvas that show a box given in points of the screen, or all of them. */
function pixels(box) {
  if (!box) return [0, 0, canvas.width, canvas.height];
  const scale = area.width / screen[0];
  const left = Math.max(Math.floor(area.left + box[0] * scale), 0);
  const top = Math.max(Math.floor(area.top + box[1] * scale), 0);
  const right = Math.min(Math.ceil(area.left + box[2] * scale), canvas.width);
  const bottom = Math.min(Math.ceil(area.top + box[3] * scale), canvas.height);
  return [left, top, Math.max(right - left, 0), Math.max(bottom - top, 0)];
}

/** Draws the part of the computer's screen under the clip, from the picture's own pixels. */
function drawScreen([x, y, w, h]) {
  const { width, height } = background.canvas;
  const perX = area.width / width;
  const perY = area.height / height;
  // Whole picture pixels, so the picture doesn't wobble while it is panned.
  const left = Math.max(Math.floor((x - area.left) / perX), 0);
  const top = Math.max(Math.floor((y - area.top) / perY), 0);
  const right = Math.min(Math.ceil((x + w - area.left) / perX), width);
  const bottom = Math.min(Math.ceil((y + h - area.top) / perY), height);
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

/** Copies a layer traced for `from` to where the view is now. A gesture leaves them behind. */
function drawLayer(layer, from, part) {
  if (from === area) {
    composed.drawImage(layer.canvas, ...part, ...part);
    return;
  }
  const ratio = area.width / from.width;
  composed.drawImage(
    layer.canvas,
    area.left - from.left * ratio, area.top - from.top * ratio,
    canvas.width * ratio, canvas.height * ratio,
  );
}

/** Puts a frame together from its layers and shows it, or only the part of it in `box`. */
function present(box = null) {
  const part = pixels(box);
  const [x, y, w, h] = part;
  if (!w || !h) return;
  within(composed, part, () => {
    // Inside the picture the opaque screen replaces every pixel.
    if (x < area.left || y < area.top || x + w > area.left + area.width || y + h > area.top + area.height) {
      composed.fillStyle = surround;
      composed.fillRect(...part);
    }
    drawScreen(part);
    if (drawing.strokes.length) drawLayer(finished, traced, part);
    const pens = activePens();
    const top = pens.pop();
    for (const stroke of pens) onScreen(composed, () => paint(composed, stroke, target(), 0, box));
    if (top && top === sketched.stroke) drawLayer(live, sketched.area, part);
    const marquee = pen?.selection?.end ? pen.selection : null;
    if (handles || marquee) outline(composed, area, screen, handles, marquee);
  });
  visible.drawImage(composed.canvas, ...part, ...part);
  if (pen?.loupe) magnify();
}

/** Expands `liveClear` to cover the device-pixel rect `[left, top, width, height]`. */
function markLive([left, top, width, height]) {
  if (!width || !height) return;
  const [right, bottom] = [left + width, top + height];
  if (!liveClear) liveClear = [left, top, right, bottom];
  else {
    if (left < liveClear[0]) liveClear[0] = left;
    if (top < liveClear[1]) liveClear[1] = top;
    if (right > liveClear[2]) liveClear[2] = right;
    if (bottom > liveClear[3]) liveClear[3] = bottom;
  }
}

/**
 * Brings the layer of the stroke being drawn up to date, tracing only what its new samples can have
 * changed. Returns the box of that, in points, or `null` for all of it.
 */
function sketch() {
  const current = primary();
  const more = current && current === sketched.stroke && area === sketched.area && isBrush(current.tool);
  const box = more ? changed(current, sketched.samples, screen) : null;
  if (!box) {
    if (liveClear) {
      live.clearRect(liveClear[0], liveClear[1], liveClear[2] - liveClear[0], liveClear[3] - liveClear[1]);
      liveClear = null;
    }
    if (current?.points.length) {
      const part = pixels(bounds(current, screen));
      if (part[2] && part[3]) {
        within(live, part, () => onScreen(live, () => paint(live, current, target(), 0, null)));
        markLive(part);
      }
    }
  } else {
    const part = pixels(box);
    within(live, part, () => {
      live.clearRect(...part);
      if (current) onScreen(live, () => paint(live, current, target(), 0, box));
    });
    markLive(part);
  }
  sketched = { stroke: current, samples: current?.points.length ?? 0, area };
  return box;
}

/** Traces the finished strokes again and shows them, or only what of them is in `box`. */
function redraw(box = null) {
  // Layers that a gesture left behind are traced again as a whole.
  if (traced !== area) box = null;
  const part = pixels(box);
  within(finished, part, () => {
    finished.clearRect(...part);
    onScreen(finished, () => {
      for (const stroke of shown()) {
        if (!box || reaches(stroke, box, screen)) paint(finished, stroke, target(), 0, box);
      }
    });
  });
  traced = area;
  if (selected.length) updateFrame();
  if (!box) sketch();
  present(box);
}

/**
 * In portrait, parks the dock just above the picture, within reach of the hand. Nothing may cover the
 * canvas, so the canvas starts below the dock, and the picture stays where it was.
 */
function park() {
  dock.style.marginTop = "";
  stage.style.removeProperty("--lift");
  lift = 0;
  if (!portrait.matches) return;
  const style = getComputedStyle(dock);
  const [top, bottom] = [parseFloat(style.marginTop), parseFloat(style.marginBottom)];
  const body = getComputedStyle(document.body);
  const height = document.body.clientHeight - parseFloat(body.paddingTop) - parseFloat(body.paddingBottom);
  const reserved = top + dock.offsetHeight + bottom;
  const picture = Math.min((stage.clientWidth * screen[1]) / screen[0], height - reserved);
  const margin = Math.max((height + reserved - picture) / 2 - PARK_GAP - dock.offsetHeight, top);
  dock.style.marginTop = `${margin}px`;
  const shift = (margin - top) / 2;
  stage.style.setProperty("--lift", `${shift}px`);
  lift = shift * devicePixelRatio;
}

function fit() {
  park();
  // Without a size there is nothing to draw, and the view would be lost to divisions by zero.
  if (!stage.clientWidth || !stage.clientHeight) return;
  for (const surface of [canvas, finished.canvas, live.canvas, composed.canvas]) {
    surface.width = Math.round(stage.clientWidth * devicePixelRatio);
    surface.height = Math.round(stage.clientHeight * devicePixelRatio);
  }
  liveClear = null;
  canvasBox = canvas.getBoundingClientRect();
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
  // A screen that fits rests above the middle while the dock is parked. A taller one covers the canvas.
  const rest = canvas.height / 2 - lift;
  const room = canvas.height - height;
  const top = Math.min(Math.max(rest - (room < 0 ? y : 0.5) * height, Math.min(room, 0)), Math.max(room, 0));
  view = { scale, x: limit(x, canvas.width, width), y: (rest - top) / height };
  area = {
    left: Math.round(canvas.width / 2 - view.x * width),
    top: Math.round(top),
    width,
    height,
  };
  if (selected.length) updateFrame();
  refresh();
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
    const points = drawing.strokes.reduce((total, stroke) => total + stroke.points.length, 0);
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
  const box = canvasBox?.width ? canvasBox : (canvasBox = canvas.getBoundingClientRect());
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
    y: anchor[1] + (canvas.height / 2 - lift - y) / (screen[1] * fitted),
  });
}

/** The point of the screen at `[x, y]` of the canvas. */
const onArea = ([x, y]) => [(x - area.left) / area.width, (y - area.top) / area.height];

// ---- Commands --------------------------------------------------------------

/** Apply one finished gesture in host order. Steps and samples can be shared between histories. */
function apply({ strokes, undo, redo }, command) {
  function change(step) {
    undo.push(perform(strokes, step));
    redo.length = 0;
  }
  function add(stroke) {
    strokes.push(stroke);
    undo.push({ remove: [strokes.length - 1] });
    redo.length = 0;
    return stroke;
  }
  switch (command.type) {
    case "edit": {
      const pending = new Map(command.changes);
      if (pending.size !== command.changes.length) return;
      const edit = [];
      for (const [index, stroke] of strokes.entries()) {
        const update = pending.get(stroke.id);
        if (update === undefined) continue;
        if (!update) return;
        if (update.note && stroke.tool !== "text") return;
        if (update.transform && stroke.tool === "text" && update.transform.scale !== 1) return;
        edit.push([index, update]);
        pending.set(stroke.id, null);
      }
      if (edit.length === pending.size && edit.length) change({ edit });
      break;
    }
    case "end": {
      const { stroke } = command;
      if (!draws(stroke)) return;
      return add(stroke.tool === "number" ? { ...stroke, number: nextNumber(strokes) } : stroke);
    }
    case "text": {
      const { id, color, size, at, text } = command;
      const points = [[...at, 0.5]];
      return add({ id, tool: "text", color, width: size, opacity: 1, fill: "outline", points, text });
    }
    case "erase": {
      const indices = strokes.flatMap(({ id }, index) => (command.ids.includes(id) ? [index] : []));
      if (indices.length) change({ remove: indices });
      break;
    }
    case "undo":
      if (undo.length) redo.push(perform(strokes, undo.pop()));
      break;
    case "redo":
      if (redo.length) undo.push(perform(strokes, redo.pop()));
      break;
    case "clear":
      if (strokes.length) change({ remove: strokes.map((_, index) => index) });
      break;
  }
}

/**
 * Inserts, edits or removes strokes in ascending index order. Returns the step that takes it back.
 */
function perform(strokes, { insert, remove, edit }) {
  if (edit) {
    const back = [];
    for (const [index, update] of edit) {
      const stroke = strokes[index];
      const [next, inverse] = exchange(stroke, update);
      strokes[index] = next;
      back.push([index, inverse]);
    }
    return { edit: back };
  }
  if (insert) {
    for (const [index, stroke] of insert) strokes.splice(index, 0, stroke);
    return { remove: insert.map(([index]) => index) };
  }
  const removed = remove.map((index) => [index, strokes[index]]);
  for (const index of remove.toReversed()) strokes.splice(index, 1);
  return { insert: removed };
}

function preview() {
  const { strokes, undo, redo } = shared;
  return { strokes: strokes.slice(), undo: undo.slice(), redo: redo.slice() };
}

/** A peer got there first, or a gesture was refused. Replay just the still-pending gestures. */
function rebase() {
  drawing = pending.length ? preview() : shared;
  for (const command of pending) apply(drawing, command);
  if (pen?.selection) dropPen();
  reconcile();
  redraw();
  refresh();
}

function commit(command, local = false) {
  if (local) {
    if (!pending.length) drawing = preview();
    pending.push(command);
  } else if (pending.length) {
    apply(shared, command);
    rebase();
    return;
  }
  const stroke = apply(drawing, command);
  if (stroke) add(stroke);
  else if (command.type === "end") {
    sketch();
    present();
  }
  else {
    if (pen?.selection) dropPen();
    reconcile();
    redraw();
  }
  refresh();
}

/** The socket delivers acknowledgements in the same order as the other tablets' gestures. */
function acknowledge(accepted) {
  const command = pending.shift();
  if (!command) return;
  if (command.type === "text") {
    const note = unheard.find(({ id }) => id === command.id);
    unheard = unheard.filter(({ id }) => id !== command.id);
    if (!accepted && note) toolbar.restore(note.text);
  }
  if (!accepted) return rebase();
  if (pending.length) apply(shared, command);
  else shared = drawing;
  if (command.type === "clear") {
    peers.clear();
    sketch();
    present();
    refresh();
  }
}

/** One more than the highest number marker there is. */
const nextNumber = (strokes) => 1 + Math.max(0, ...strokes.map(({ number }) => number ?? 0));

function startStroke({ type, pen, ...style }) {
  const stroke = { ...style, points: [] };
  if (stroke.tool === "number") stroke.number = nextNumber(drawing.strokes);
  return stroke;
}

function extend(stroke, samples) {
  const start = stroke.points.length;
  stroke.points.push(...samples);
  // A shape keeps the two corners it is dragged between.
  if (!isBrush(stroke.tool)) stroke.points = [stroke.points[0], stroke.points.at(-1)].slice(0, stroke.points.length);
  // A position that repeats changes how the segment before it ends, which appending can't take back.
  const rests = samples.some(([x, y], index) => {
    const before = stroke.points[start + index - 1];
    return before && before[0] === x && before[1] === y;
  });
  // `live` is behind while a frame is awaited.
  const upToDate = stroke === sketched.stroke && area === sketched.area && sketched.samples === start;
  if (appendable(stroke) && upToDate && !rests) {
    // Straight to the visible canvas, without waiting for a frame.
    for (const context of [visible, live]) onScreen(context, () => paint(context, stroke, target(), start));
    markLive(pixels(changed(stroke, start, screen)));
    sketched.samples = stroke.points.length;
  } else {
    previewRequest ||= requestAnimationFrame(() => {
      previewRequest = 0;
      if (!primary()) return;
      const box = sketch();
      present(peers.size > 1 || (current && peers.size) ? null : box);
    });
  }
}

/** Copies the finished stroke to the permanent layer. */
function add(stroke) {
  // On first input or after returning to Chrome, both the new stroke and earlier ink can be clipped.
  const local = stroke.id === localStrokeId;
  const recover = recoverStroke === "any" || (recoverStroke === "local" && local);
  // A layer left behind by a gesture is traced again where the view is now.
  if (recover || traced !== area) {
    redraw();
    if (recover) {
      recoverStroke = local ? null : "local";
      restorePicture();
    }
    return;
  }
  const brush = isBrush(stroke.tool);
  const box = bounds(stroke, screen);
  // A note can arrive while another stroke still needs the live layer.
  if (primary() || live.isContextLost?.()) {
    onScreen(finished, () => paint(finished, stroke, target()));
    if (primary() !== sketched.stroke) sketch();
  } else {
    const part = pixels(box);
    if (part[2] && part[3]) {
      // In Chrome, drawing a rectangle directly over earlier ink can clip it to the rectangle.
      // Copy from live like a brush, but always trace the final corners: a preview can be a frame behind.
      if (!brush || sketched.stroke !== stroke || sketched.samples !== stroke.points.length || sketched.area !== area) {
        live.clearRect(...part);
        within(live, part, () => onScreen(live, () => paint(live, stroke, target())));
        markLive(part);
      }
      finished.drawImage(live.canvas, ...part, ...part);
    }
  }
  // A shape may have shrunk since its last preview.
  present(brush || stroke.tool === "text" ? box : null);
}

/** Sample packets update just the live layer. Only the lift enters undo history. */
function issue(command) {
  if (!socket) return;
  send(command);
  switch (command.type) {
    case "begin":
      current = startStroke(command);
      sketch();
      refresh();
      break;
    case "points":
      extend(current, command.points);
      break;
    case "cancel":
      current = null;
      sketch();
      present();
      refresh();
      break;
    case "end": {
      const stroke = current;
      current = null;
      commit({ type: "end", stroke }, true);
      break;
    }
    case "visibility":
      visibility(command.visible, true);
      break;
    default:
      commit(command, true);
  }
}

function receiveStroke(message) {
  const stroke = peers.get(message.pen);
  if (message.type === "begin") {
    if (stroke) receiveStroke({ type: "end", pen: message.pen });
    peers.set(message.pen, startStroke(message));
    if (primary() !== sketched.stroke) sketch();
    refresh();
  } else if (stroke) {
    if (message.type === "points") return extend(stroke, message.points);
    peers.delete(message.pen);
    if (message.type === "end") commit({ type: "end", stroke });
    else {
      sketch();
      present();
      refresh();
    }
  }
}

function visibility(visible, local = false) {
  if (!local) confirmedVisibility = visible;
  shownOnComputer = visible;
  if (!visible) resetHover();
  refresh();
}

let encoder = null;

function startEncoder() {
  const worker = new Worker("png.js");
  const running = new Set();
  function stop() {
    worker.terminate();
    if (encoder?.worker === worker) encoder = null;
    for (const fail of running) fail();
  }
  worker.onerror = stop;
  return { worker, running, stop };
}

/** The PNG of what `canvas` holds, which leaves it empty. */
function toPng(canvas) {
  const { worker, running, stop } = encoder ??= startEncoder();
  const picture = canvas.transferToImageBitmap();
  const { port1, port2 } = new MessageChannel();
  return new Promise((resolve, reject) => {
    const timer = setTimeout(stop, ENCODE_TIMEOUT_MS);
    function finish() {
      clearTimeout(timer);
      port1.close();
      running.delete(fail);
    }
    function fail() {
      finish();
      reject(new Error("could not make the PNG"));
    }
    running.add(fail);
    port1.onmessageerror = fail;
    port1.onmessage = ({ data }) => {
      if (!data) return fail();
      finish();
      resolve(data);
    };
    try {
      worker.postMessage(picture, [picture, port2]);
    } catch {
      picture.close();
      fail();
    }
  });
}

/** Only a frozen view needs to send the picture too. The computer no longer has it. */
async function sendDrawing(action) {
  const connection = socket;
  const share = shareId;
  const { width, height } = background.canvas;
  const drawing = new OffscreenCanvas(width, height).getContext("2d");
  if (frozen) {
    drawing.drawImage(background.canvas, 0, 0);
    action |= FROZEN;
  }
  const whole = { left: 0, top: 0, width, height, screen };
  for (const stroke of shown()) paint(drawing, stroke, whole);
  for (const stroke of activePens()) paint(drawing, stroke, whole);
  const png = await toPng(drawing.canvas);
  // A later connection would take the answer for that of a later snapshot.
  if (socket !== connection) return;
  if (shareId !== share || !socket || document.body.dataset.state !== "ready") throw new Error("the share ended");
  const header = new DataView(new ArrayBuffer(5));
  header.setUint8(0, action);
  header.setUint32(1, share, true);
  socket.send(new Blob([header, png]));
}

/** Has the computer keep the drawing over its screen. */
async function takeSnapshot() {
  if (taking) return;
  const connection = socket;
  taking = true;
  try {
    await sendDrawing(SNAPSHOT);
  } catch {
    if (socket === connection) snapshotTaken(false);
  }
}

function snapshotTaken(saved) {
  if (!taking) return;
  taking = false;
  toolbar.notify(saved ? "Snapshot saved" : "Couldn't save. Try again.");
}

// ---- Pen input -------------------------------------------------------------

/** Takes the colour of the next point of the screen the pen touches, if it is wanted. */
let sampler = null;
/** The kind of pointer that is asking to write a text, for which the panel opens once it lifts. */
let writing = null;
/** Whether the font of texts has loaded, to measure them with. */
let lettered = false;
/**
 * The notes placed that the computer isn't known to have, as they were written. A dead connection
 * takes what is sent without a word, and is only noticed seconds later.
 */
let unheard = [];

const clamp = (value) => Math.min(Math.max(value, 0), 1);
// A mouse counts as a pen.
const isPen = (event) => event.pointerType !== "touch";

/**
 * Until a pen shows up, one finger draws. From then on fingers only move the view, unless drawing
 * with one is chosen in "More".
 */
let penDevice = false;
let fingerChosen = false;
try {
  const kept = localStorage.getItem(PEN_DEVICE);
  penDevice = kept !== null;
  fingerChosen = kept === "finger";
} catch {
  // Blocked storage: the pen is noticed again on the next visit.
}
const fingerDraws = () => !penDevice || fingerChosen;

function rememberPen() {
  try {
    localStorage.setItem(PEN_DEVICE, fingerChosen ? "finger" : "1");
  } catch {
    // Blocked or full storage keeps it for this visit only.
  }
}

// Rounded as the computer rounds them, so that both agree on whether two corners are the same.
function toSample(event) {
  const [x, y] = onArea(onCanvas(event));
  // A finger has no pressure, and what browsers report for it varies. Brushes get their middle width.
  return [clamp(x), clamp(y), isPen(event) ? event.pressure : 0.5].map(Math.fround);
}

/** Whether the pointer is over the screen and not over the bars around it. */
function isOnScreen(event) {
  return onArea(onCanvas(event)).every((side) => side >= 0 && side <= 1);
}

let hoverRequest = null;
let pendingHover = null;
let lastHover = null;

/** Discards only the position waiting for the next frame. */
function cancelHover() {
  if (hoverRequest !== null) cancelAnimationFrame(hoverRequest);
  hoverRequest = pendingHover = null;
}

/** Once the pointer is cleared or disconnected, the next position is new. */
function resetHover() {
  cancelHover();
  lastHover = null;
}

/** A stroke or a departure clears the pointer before any more samples can be sent. */
function clearHover() {
  if (lastHover) send({ type: "hover", at: null });
  resetHover();
}

/** Only the latest position in a frame matters, at the precision the computer keeps. */
function hover(event) {
  if (!socket || !shownOnComputer || document.body.dataset.state !== "ready") return;
  const [x, y] = onArea(onCanvas(event));
  pendingHover = x >= 0 && x <= 1 && y >= 0 && y <= 1 ? [Math.fround(x), Math.fround(y)] : null;
  hoverRequest ??= requestAnimationFrame(() => {
    hoverRequest = null;
    const at = pendingHover;
    if (at?.[0] === lastHover?.[0] && at?.[1] === lastHover?.[1]) return;
    send({ type: "hover", at });
    lastHover = at;
  });
}

/** The colour of the computer's screen at a sample. */
function colorAt([x, y]) {
  const { width, height } = background.canvas;
  const [red, green, blue] = background.getImageData(
    Math.min(Math.floor(x * width), width - 1),
    Math.min(Math.floor(y * height), height - 1),
    1,
    1,
  ).data;
  return (red << 16) | (green << 8) | blue;
}

/** The strokes the pen touches between two samples, from bottom to top. */
const crossed = (from, to) => shown().filter((stroke) => hits(stroke, from, to, screen));

const loupe = byId("loupe").getContext("2d");

/** Shows the loupe above a finger. With no room there it goes beside it, as the hand is below. */
function placeLoupe({ clientX, clientY }, size) {
  const element = loupe.canvas;
  const pixels = Math.round(size * devicePixelRatio);
  if (element.hidden || element.width !== pixels) {
    element.hidden = false;
    element.width = element.height = pixels;
    element.style.width = element.style.height = `${size}px`;
  }
  const above = clientY - LOUPE_GAP - size;
  const beside = clientX < innerWidth / 2 ? clientX + LOUPE_GAP : clientX - LOUPE_GAP - size;
  const left = Math.min(Math.max(above < 4 ? beside : clientX - size / 2, 4), innerWidth - size - 4);
  element.style.translate = `${left}px ${Math.max(above, 4)}px`;
}

/** Fills the loupe with the picture around the end of the shape under the finger. */
function magnify() {
  const end = current?.points.at(-1);
  if (!end) return;
  const { width } = loupe.canvas;
  const side = width / LOUPE_ZOOM;
  loupe.fillStyle = surround;
  loupe.fillRect(0, 0, width, width);
  loupe.drawImage(
    composed.canvas,
    area.left + end[0] * area.width - side / 2, area.top + end[1] * area.height - side / 2, side, side,
    0, 0, width, width,
  );
}

/** Shows the color under a finger that is picking one. */
function probe(event) {
  pen.color = colorAt(toSample(event));
  placeLoupe(event, SAMPLE_PX);
  loupe.fillStyle = `#${pen.color.toString(16).padStart(6, "0")}`;
  loupe.fillRect(0, 0, loupe.canvas.width, loupe.canvas.height);
}

/** Hides the strokes under the eraser, which the computer removes when the pen lifts. */
function erase(touched) {
  for (const stroke of touched) {
    pen.erased.add(stroke.id);
    redraw(bounds(stroke, screen));
  }
}

/** Erases all it crosses on the way to `event`, once the pen has moved from where it came down. */
function sweep(event) {
  const [x, y] = pen.contact;
  pen.swept ||= Math.hypot(event.clientX - x, event.clientY - y) > (pen.dismissing ? FINGER_SLOP_PX : TREMBLE_PX);
  if (!pen.swept) return;
  const to = toSample(event);
  erase(crossed(pen.at, to));
  pen.at = to;
}

/** The end of the shape from `a` to `b` as a square, a circle or at a multiple of 45°. */
function constrained(tool, a, b) {
  const [width, height] = screen;
  const [ax, ay] = [a[0] * width, a[1] * height];
  const [dx, dy] = [b[0] * width - ax, b[1] * height - ay];
  let x, y;
  if (EVEN_SHAPES.includes(tool)) {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    [x, y] = [dx < 0 ? -side : side, dy < 0 ? -side : side];
  } else {
    const angle = Math.floor((Math.atan2(dy, dx) * 4) / Math.PI + 0.5) * (Math.PI / 4);
    const length = Math.hypot(dx, dy);
    // A cosine of 90° is not quite zero, and would count as going off the side.
    [x, y] = [Math.cos(angle), Math.sin(angle)].map((part) => (Math.abs(part) < 1e-9 ? 0 : part * length));
  }
  // What would leave the screen is shortened as a whole, so the shape stays constrained.
  const room = (delta, from, size) => (delta > 0 ? (size - from) / delta : delta < 0 ? -from / delta : 1);
  const fraction = Math.min(1, room(x, ax, width), room(y, ay, height));
  return [clamp((ax + fraction * x) / width), clamp((ay + fraction * y) / height), b[2]].map(Math.fround);
}

/** Sends the end of the shape being dragged. */
function reshape() {
  const snapped = CONSTRAINABLE.includes(current.tool) && (pen.snapped || toolbar.constrain());
  issue({ type: "points", points: [snapped ? constrained(current.tool, pen.start, pen.end) : pen.end] });
}

/** Moves the end of a shape, and watches for the pen holding it still. */
function drag({ clientX, clientY }, sample) {
  pen.end = sample;
  const from = ([x, y]) => Math.hypot(clientX - x, clientY - y);
  if (CONSTRAINABLE.includes(current.tool) && !toolbar.constrain()) {
    const moved = pen.anchor ? from(pen.anchor) : Infinity;
    if (moved > (pen.snapped ? HOLD_RELEASE_PX : TREMBLE_PX) || (!pen.timer && !pen.snapped)) {
      clearTimeout(pen.timer);
      pen.anchor = [clientX, clientY];
      pen.snapped = false;
      pen.timer = from(pen.contact) >= HOLD_ARM_PX ? setTimeout(snap, HOLD_MS) : 0;
    }
  }
  reshape();
}

function snap() {
  if (!pen || current?.id !== pen.id) return;
  pen.snapped = true;
  reshape();
}

// ---- Selection -------------------------------------------------------------

function updateFrame() {
  const items = selected.map((s) => pen?.preview?.get(s) ?? s);
  handles = items.length ? frame(items, screen, unit()) : null;
}

function select(items) {
  selected = items;
  updateFrame();
  present();
  refresh();
}

/** History and other devices can remove, regroup or replace the selected strokes. */
function reconcile() {
  if (!selected.length) return;
  const { strokes } = drawing;
  const ids = new Set(selected.map((s) => s.id));
  const groups = new Set(strokes.filter((s) => ids.has(s.id) && s.group).map((s) => s.group));
  selected = strokes.filter((s) => ids.has(s.id) || groups.has(s.group));
  if (!selected.length) handles = null;
}

function edit(changes) {
  if (!changes.length) return;
  issue({ type: "edit", ticket: Math.floor(Math.random() * 2 ** 53), changes });
}

function updateNote(stroke, properties) {
  if (Object.entries(properties).every(([key, value]) => stroke[key] === value)) return null;
  const note = { ...noteEdit(stroke), ...properties };
  if (tooLong(note.text)) return "500 characters max";
  // Keep the first line anchored even when changing a note inside a group.
  const layout = layOut(note.text, note.width, [0, 0], screen, note.bold);
  if (!layout) return "Doesn't fit here.";
  note.text = layout.text;
  note.transform = { ...note.transform };
  const changes = fitEdits([stroke], [{ note }], screen, unit());
  if (!changes) return "Doesn't fit here.";
  edit(changes);
  return null;
}

function editText(stroke) {
  toolbar.edit(stroke, ({ text, size }) => {
    const note = selected.find(({ id }) => id === stroke.id);
    if (!note || note.text !== stroke.text || note.width !== stroke.width) return "The note changed. Select it again.";
    return updateNote(note, { text, width: size === Math.round(note.width) ? note.width : size });
  });
}

function previewSelection(sample) {
  const gesture = pen.selection;
  const changes = dragSelection(gesture, sample, screen, unit());
  if (!changes) return;
  gesture.changes = changes;
  if (!changes.length) return present();
  pen.preview = new Map(changes.map(([, update], i) => {
    const stroke = gesture.items[i];
    return [stroke, exchange(stroke, update)[0]];
  }));
  redraw();
}

function finishSelection(gesture, cancelled) {
  if (cancelled) {
    lastTap = null;
    select(gesture.previous);
    redraw();
  } else if (gesture.end) {
    lastTap = null;
    select(enclosed(drawing.strokes, gesture, screen));
  } else if (gesture.changes) {
    lastTap = null;
    edit(gesture.changes);
  } else if (gesture.hit?.tool === "text") {
    const now = performance.now();
    if (lastTap?.stroke === gesture.hit && now - lastTap.time < 420) {
      lastTap = null;
      editing = gesture.hit;
    } else lastTap = { stroke: gesture.hit, time: now };
  } else lastTap = null;
}

/**
 * What a tap with the text tool does: places the note, or asks for one if there is none. `closed` is
 * the panel the tap has just closed, as `toolbar.contact` says it.
 */
function tapText({ color, size, text }, sample, closed, pointerType) {
  // Without a text there is nothing to place. A tap that only closed a panel asks for none.
  if (!text) {
    writing = closed ? null : pointerType;
    return;
  }
  // The pen that closes the note's panel places nothing: a stroke of handwriting can start just outside
  // the field. Nor can a note be measured before its font has loaded.
  if (closed === "note" || !lettered) return;
  if (tooLong(text)) {
    toolbar.notify("500 characters max");
    return;
  }
  const note = layOut(text, size, sample.slice(0, 2), screen);
  if (!note) {
    toolbar.notify("Doesn't fit here.");
    return;
  }
  const id = Math.floor(Math.random() * 2 ** 53);
  localStrokeId = id;
  issue({ type: "text", id, color, size, ...note });
  unheard.push({ id, text });
  toolbar.placed();
  select([drawing.strokes.at(-1)]);
}

// In Chrome the picture outside the updated box can go black on return or first contact.
let firstContact = true;
let restoreRequest = 0;
function restorePicture() {
  restoreRequest ||= requestAnimationFrame(() => {
    restoreRequest = 0;
    present();
  });
}

/**
 * Starts what a contact on the screen does: sampling a color, writing, erasing or a stroke. `closed`
 * is the panel it has just closed, if any: a finger that closed one only acts once it moves.
 */
function press(event, sample, closed = null) {
  if (firstContact && hasPicture) {
    firstContact = false;
    restorePicture();
  }
  editing = null;
  const finger = !isPen(event);
  const dismissing = finger && Boolean(closed);
  const down = {
    pointer: event.pointerId,
    finger,
    dismissing,
    contact: [event.clientX, event.clientY],
    since: performance.now(),
    /** The farthest a finger has gone from where it came down, and where it is on the canvas. */
    reach: 0,
    // Only for a finger: reading it costs a pen time on every contact.
    last: finger ? onCanvas(event) : null,
  };
  if (sampler && finger) {
    // Its own finger hides the point, so the color shows above it and is taken on lifting.
    canvas.setPointerCapture(event.pointerId);
    pen = { ...down, sampling: true };
    probe(event);
    return;
  }
  if (sampler) {
    sampler(colorAt(sample));
    sampler = null;
    return;
  }
  const style = toolbar.style();
  if (style.tool === "select" || (style.tool === "text" && !style.text)) {
    if (closed && (closed === "note" || finger || selected.length)) return;
    const selection = pick(drawing.strokes, selected, screen, unit(), sample, style.tool === "text");
    if (selection) {
      clearHover();
      canvas.setPointerCapture(event.pointerId);
      selection.previous = selected;
      pen = { ...down, selection };
      select(selection.items);
      return;
    }
    if (selected.length) {
      lastTap = null;
      select([]);
      return;
    }
  }
  if (style.tool === "text") {
    if (!finger) {
      tapText(style, sample, closed, event.pointerType);
      return;
    }
    // A finger acts on lifting, as it may be half of a pinch.
    canvas.setPointerCapture(event.pointerId);
    pen = { ...down, tap: { style, sample } };
    return;
  }
  canvas.setPointerCapture(event.pointerId);
  if (style.tool === "eraser") {
    pen = { ...down, erased: new Set(), at: sample, swept: false };
    // A tap takes only the stroke in front of those under it.
    if (!dismissing) erase(crossed(sample, sample).slice(-1));
    return;
  }
  const id = Math.floor(Math.random() * 2 ** 53);
  pen = { ...down, id, style, start: sample, end: sample };
  // A finger's samples are held back at first, here and on the computer: it may be half of a pinch.
  if (finger) {
    pen.held = [sample];
    return;
  }
  begin([sample]);
}

/** Starts the stroke of the contact with its first samples. */
function begin(points) {
  clearHover();
  pen.held = null;
  issue({ type: "begin", id: pen.id, ...pen.style });
  localStrokeId = pen.id;
  issue({ type: "points", points });
  pen.loupe = pen.finger && !isBrush(pen.style.tool);
}

canvas.addEventListener("pointerdown", (event) => {
  if (!isPen(event) || !socket) return;
  dropTouches();
  // Read before the toolbar changes anything, or reading would wait for the styles to be worked out.
  const [x, y] = onArea(onCanvas(event));
  const sample = x >= 0 && x <= 1 && y >= 0 && y <= 1 ? [x, y, event.pressure].map(Math.fround) : null;
  const closed = toolbar.contact();
  writing = null;
  // A second pen is ignored.
  if (pen || !sample) return;
  press(event, sample, closed);
});

// Only a click, after the pen lifts, may bring up the keyboard.
function openEdit() {
  if (editing && selected.includes(editing)) editText(editing);
  editing = null;
}
canvas.addEventListener("click", (event) => {
  openEdit();
  if (writing && writing === event.pointerType) toolbar.write();
  writing = null;
});
// A finger that draws gets no click, see `touchstart` below. The end of its touch may too, and comes
// after the browser has closed panels for the lift.
// A stylus sends touches too, and its own click is still to come.
canvas.addEventListener("touchend", () => {
  openEdit();
  if (writing !== "touch") return;
  toolbar.write();
  writing = null;
});

// `pointerrawupdate` skips the wait for the next frame, but only exists in secure contexts.
const moveEvent = "onpointerrawupdate" in window ? "pointerrawupdate" : "pointermove";
canvas.addEventListener(moveEvent, (event) => {
  // The finger that draws goes the way of the pen. Other fingers only move the view.
  if (pen ? pen.pointer !== event.pointerId : !isPen(event)) return;
  if (!pen) return hover(event);
  const coalesced = event.getCoalescedEvents?.() ?? [];
  const events = coalesced.length ? coalesced : [event];
  if (pen.finger) {
    const [x, y] = pen.contact;
    pen.reach = Math.max(pen.reach, Math.hypot(event.clientX - x, event.clientY - y));
    pen.last = onCanvas(event);
    if (pen.sampling) return probe(event);
    // Nothing follows the finger until it lifts.
    if (pen.tap) return;
    if (pen.held) {
      pen.held.push(...events.map(toSample));
      if (pen.reach <= FINGER_SLOP_PX) return;
      const { held } = pen;
      begin(held);
      if (!isBrush(current.tool)) {
        drag(event, held.at(-1));
        placeLoupe(event, LOUPE_PX);
      }
      return;
    }
  }
  if (pen.selection) {
    const [x, y] = pen.contact;
    if (pen.selection.changes || Math.hypot(event.clientX - x, event.clientY - y) > (pen.finger ? FINGER_SLOP_PX : 3)) {
      const gesture = pen.selection;
      gesture.latest = toSample(event);
      gesture.request ||= requestAnimationFrame(() => {
        gesture.request = 0;
        if (pen?.selection === gesture) previewSelection(gesture.latest);
      });
    }
    return;
  }
  if (!pen.erased && current?.id === pen.id) {
    if (isBrush(current.tool)) issue({ type: "points", points: events.map(toSample) });
    else {
      drag(event, toSample(events.at(-1)));
      if (pen.loupe) placeLoupe(event, LOUPE_PX);
    }
    return;
  }
  if (pen.erased) events.forEach(sweep);
  // Only what can hover points at the computer's screen.
  if (!pen.finger) hover(event);
});

function dropPen() {
  clearTimeout(pen?.timer);
  if (pen?.selection?.request) cancelAnimationFrame(pen.selection.request);
  pen = null;
  loupe.canvas.hidden = true;
}

/** Finishes what the pen is doing, or takes it back if the contact was `cancelled`. */
function liftPen(cancelled = false) {
  if (!pen) return;
  // A finger that lifted without moving leaves its dot, unless the tap was to close a panel. With a
  // shape it is a tap, jitter and all.
  if (pen.held && !cancelled && !pen.dismissing) begin(isBrush(pen.style.tool) ? pen.held : pen.held.slice(0, 1));
  const { id, erased, sampling, color, tap, reach, since, dismissing, selection } = pen;
  if (!cancelled && selection?.request) previewSelection(selection.latest);
  dropPen();
  if (selection) return finishSelection(selection, cancelled);
  if (tap) {
    // Only a tap: a finger that dragged or rested asks for nothing.
    const tapped = reach <= FINGER_SLOP_PX && performance.now() - since < TAP_MS;
    if (!cancelled && !dismissing && tapped) tapText(tap.style, tap.sample, null, "touch");
    return;
  }
  if (sampling) {
    // Cancelled, the sampler keeps waiting.
    if (!cancelled) {
      sampler?.(color);
      sampler = null;
    }
    return;
  }
  if (erased) {
    if (cancelled) redraw();
    else if (erased.size) issue({ type: "erase", ids: [...erased] });
    return;
  }
  if (current?.id !== id) return;
  issue({ type: cancelled ? "cancel" : "end" });
  const last = drawing.strokes.at(-1);
  if (last?.id === id) toolbar.used(last.color);
}

// The capture is also lost after a `pointerup`, when the stroke has already ended.
for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) {
  canvas.addEventListener(type, (event) => {
    if (pen?.pointer === event.pointerId) liftPen(type !== "pointerup");
  });
}
canvas.addEventListener("pointerleave", (event) => {
  if (isPen(event)) clearHover();
});
// While the pen or a finger draws, a press on the dock would resize the canvas or lose the stroke.
// This also stops the keyboard shortcuts that press its buttons.
addEventListener("click", (event) => {
  if (!pen) return;
  event.preventDefault();
  event.stopPropagation();
}, true);
// Or a quick stroke or swipe on the picture would become a fling, and the next tap would only stop
// it. On the window, as on the canvas it fails after a panel closes. Not with a panel still open:
// that is a finger that doesn't draw, and the browser closes the panel on its tap. Never for a pen's
// own contact, which needs its click to write a text.
addEventListener("touchstart", (event) => {
  if (event.target === canvas && !penTouching && (pen || !toolbar.panelOpen())) event.preventDefault();
}, { passive: false });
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
/**
 * The fingers that landed beside the picture and haven't moved since: when and where each did. A
 * thumb that only holds the device is one of them.
 */
const beside = new Map();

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
  beside.clear();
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
    if (!penDevice) {
      penDevice = true;
      rememberPen();
      // "More" gets the switch.
      refresh();
    }
    // A pen coming near while fingers draw or move the view means they were the palm.
    if (pen?.finger) liftPen(true);
    if (!touches.size) return;
    if (moving) setView(untouched);
    dropTouches();
  }, true);
}

// What a touch does is decided as it lands, so a palm never turns into a finger later.
canvas.addEventListener("pointerdown", (event) => {
  if (isPen(event) || !socket || penTouching || performance.now() - penSeen < PALM_GRACE_MS) return;
  const drawing = pen?.finger ? pen : null;
  if (drawing) {
    // A mark worth keeping goes on, and this finger does nothing. Sampling and a tap have none to keep.
    if (!drawing.sampling && !drawing.tap && performance.now() - drawing.since > PINCH_MS && drawing.reach > PINCH_PX) return;
    liftPen(true);
  } else if (fingerDraws() && !pen && isOnScreen(event)
      && [...touches.keys()].every((id) => performance.now() - beside.get(id)?.since > PINCH_MS)) {
    // Nothing else is down but what has rested beside the picture, and that takes no part.
    dropTouches();
    // What lies over the canvas goes, as for the pen. But tapping outside is how a panel is closed,
    // and nobody means to draw with that.
    const sample = toSample(event);
    writing = null;
    press(event, sample, toolbar.touch());
    return;
  }
  if (!moving) untouched = view;
  // The finger that was drawing is now the first of the pinch.
  if (drawing) touches.set(drawing.pointer, drawing.last);
  touches.set(event.pointerId, onCanvas(event));
  if (!isOnScreen(event)) beside.set(event.pointerId, { since: performance.now(), x: event.clientX, y: event.clientY });
  grip();
});
canvas.addEventListener("pointermove", (event) => {
  if (!touches.has(event.pointerId)) return;
  touches.set(event.pointerId, onCanvas(event));
  const rest = beside.get(event.pointerId);
  if (rest && Math.hypot(event.clientX - rest.x, event.clientY - rest.y) > FINGER_SLOP_PX) beside.delete(event.pointerId);
  if (!pinch) return;
  const [distance, middle] = span();
  zoomAround(pinch.anchor, middle, (pinch.scale * distance) / pinch.distance);
});
for (const type of ["pointerup", "pointercancel"]) {
  canvas.addEventListener(type, (event) => {
    if (!touches.delete(event.pointerId)) return;
    beside.delete(event.pointerId);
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

/** What the toolbar can ask for. */
const actions = {
  done: () => {
    lastTap = null;
    select([]);
  },
  editText: () => editText(selected[0]),
  format: (key) => updateNote(selected[0], { [key]: !selected[0][key] }),
  resize: (step) => updateNote(selected[0], { width: Math.min(96, Math.max(12, Math.round(selected[0].width) + step)) }),
  group: () => {
    const group = grouped(selected) ? 0 : 1 + Math.floor(Math.random() * (2 ** 53 - 1));
    edit(selected.map(({ id }) => [id, { group }]));
  },
  recolor: (color) => edit(selected.filter((s) => s.color !== color).map(({ id }) => [id, { color }])),
  undo: () => issue({ type: "undo" }),
  redo: () => issue({ type: "redo" }),
  clear: () => issue({ type: "clear" }),
  setVisible: (visible) => issue({ type: "visibility", visible }),
  copy: () => sendDrawing(COPY).catch(() => toolbar.notify("Couldn't copy. Try again.")),
  snapshot: takeSnapshot,
  // Moving the view under the pen would break its stroke.
  resetZoom: () => {
    if (!pen) showAll();
  },
  /** Gives `callback` the colour under the next contact of the pen; `null` gives up. */
  sample: (callback) => (sampler = callback),
  setFingerDraws: (draws) => {
    fingerChosen = draws;
    rememberPen();
    refresh();
  },
};

const toolbar = createToolbar(actions);

/** Tells the toolbar what it can do now. */
function refresh() {
  toolbar.update({
    selected,
    grouped: grouped(selected),
    canUndo: drawing.undo.length > 0 || Boolean(current),
    canRedo: drawing.redo.length > 0,
    empty: !drawing.strokes.length && !primary(),
    visible: shownOnComputer,
    frozen: Boolean(frozen),
    hasPicture,
    zoom: view.scale,
    // Nor is there anything to act on while nothing is shared.
    connected: document.body.dataset.state === "ready",
    stalled: stalled && !frozen,
    latency,
    snapshots,
    penDevice,
    fingerChosen,
  });
}

// ---- Connection ------------------------------------------------------------

function send(message) {
  socket?.send(JSON.stringify({ ...message, share: shareId }));
}

function setState(state, title = "", detail = "") {
  document.body.dataset.state = state;
  byId("message").querySelector("strong").textContent = title;
  byId("message").querySelector("span").textContent = detail;
  refresh();
}

/** Gives up the connection there is, or the one being tried, and starts another. */
let startOver = null;

function connect() {
  const session = new AbortController();
  const sockets = new Set();
  let retry = 0;
  startOver = () => {
    clearTimeout(retry);
    session.abort();
    for (const opened of sockets) opened.close();
    connect();
  };

  function open(path, onMessage) {
    const opened = new WebSocket(`ws://${location.host}/${path}`);
    const share = path === "screen" ? shareId : undefined;
    const { signal } = session;
    opened.binaryType = "arraybuffer";
    sockets.add(opened);
    opened.addEventListener("open", () => {
      opened.send(JSON.stringify({ type: "hello", token: location.hash.slice(1), share }));
    }, { signal });
    opened.addEventListener("message", ({ data }) => onMessage(opened, data), { signal });
    opened.addEventListener("close", ({ code }) => {
      sockets.delete(opened);
      if (path === "ink" || opened === pictures) end(code);
    }, { signal });
    return opened;
  }

  /** Open only while this device is watching live. */
  let pictures = null;

  function stopPictures() {
    clearTimeout(retryPicture);
    pictures?.close();
    pictures = null;
  }

  let retryPicture = 0;
  function watch() {
    pictures = open("screen", (opened, data) => {
      showChange(opened, data).catch(() => {
        // A missing delta cannot be acknowledged. Start again with a whole frame.
        if (opened !== pictures || session.signal.aborted) return;
        stopPictures();
        hasPicture = false;
        refresh();
        retryPicture = setTimeout(watch, RETRY_MS);
      });
    });
  }
  session.signal.addEventListener("abort", () => clearTimeout(retryPicture));

  function resize(size) {
    screen = size;
    clearHover();
    fit();
  }

  // Keep the clean background and the ink connection. Reopening starts with a whole picture,
  // however many changes this device missed.
  actions.freeze = () => {
    if (!hasPicture) return;
    if (frozen) {
      const size = frozen;
      frozen = null;
      hasPicture = false;
      if (size !== screen) resize(size);
      watch();
    } else {
      frozen = screen;
      stopPictures();
    }
    refresh();
  };

  /** Takes what the computer shares now: something of `command.screen` points, or nothing if `null`. */
  function share(command) {
    if (!command.screen || command.type === "share" || !pictures) {
      stopPictures();
      frozen = null;
      hasPicture = false;
      background.reset();
    }
    if (command.type === "share" || !command.screen) {
      pending.length = 0;
      shownOnComputer = confirmedVisibility;
      peers.clear();
      current = null;
      shared = drawing = { strokes: [], undo: [], redo: [] };
      unheard = [];
      select([]);
      resetHover();
      redraw();
    }
    shareId = command.share ?? shareId;
    if (command.screen) {
      resize(command.screen);
      setState("ready");
      if (!pictures) watch();
      return;
    }
    setState("idle", "Nothing is being shared", "Choose what to share on your computer.");
  }

  function end(code) {
    session.abort();
    for (const opened of sockets) opened.close();
    socket = null;
    pending.length = 0;
    dropPen();
    dropTouches();
    current = null;
    peers.clear();
    penTouching = false;
    select([]);
    frozen = null;
    hasPicture = false;
    resetHover();
    latency = null;
    stalled = false;
    if (code === INVALID_TOKEN) {
      startOver = null;
      setState("expired", "QR code expired", "Scan the new QR code in Strayink.");
    } else if (code === APP_CLOSED) {
      startOver = null;
      setState("closed", "Strayink was closed", "Open it again on your computer and scan the new QR code.");
    } else {
      // A screen that goes off or another app in front cuts the connection too, and nothing failed.
      if (document.hidden) setState("connecting", "Connecting…");
      else setState("connecting", "Reconnecting…", "Check that Strayink is open on your computer.");
      retry = setTimeout(connect, RETRY_MS);
    }
    // After the state changed, which takes the notices away. The computer may have kept it.
    if (taking) toolbar.notify("Connection lost");
    taking = false;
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
        myPen = message.pen;
        stalled = false;
        pending.length = 0;
        const { strokes, undo, redo } = message;
        shared = drawing = { strokes, undo, redo };
        peers.clear();
        for (const [id, stroke] of message.active) peers.set(id, stroke);
        current = null;
        dropPen();
        // A note that never reached the computer goes back to the field.
        const lost = unheard.filter(({ id }) => !strokes.some((stroke) => stroke.id === id));
        unheard = [];
        toolbar.restore(lost.map(({ text }) => text).join("\n"));
        snapshots = message.snapshots;
        visibility(message.visible);
        share(message);
        if (document.hidden) send({ type: "away" });
        // Frequent pings also keep the tablet's Wi-Fi radio out of power saving.
        const pings = setInterval(ping, PING_INTERVAL_MS);
        session.signal.addEventListener("abort", () => clearInterval(pings));
        break;
      }
      case "pong": {
        roundTrips.push(performance.now() - message.sent);
        if (roundTrips.length > PING_HISTORY) roundTrips.shift();
        const median = roundTrips.toSorted((a, b) => a - b)[Math.floor(roundTrips.length / 2)];
        const next = Math.ceil(median);
        if (latency !== next) {
          latency = next;
          refresh();
        }
        break;
      }
      case "recording":
        stalled = Boolean(message.failing);
        refresh();
        break;
      case "copied":
        toolbar.notify(message.ok ? "Copied to computer" : "Couldn't copy. Try again.");
        break;
      case "snapshot":
      case "snapshots":
        snapshots = message.count;
        if (message.type === "snapshot") snapshotTaken(message.saved);
        refresh();
        break;
      case "begin":
      case "points":
      case "end":
      case "cancel":
        receiveStroke(message);
        break;
      case "visibility":
        visibility(message.visible);
        break;
      case "ack":
        acknowledge(message.accepted);
        break;
      case "edit":
        if (pending[0]?.ticket === message.ticket) acknowledge(true);
        else commit(message);
        break;
      case "clear":
        // The computer may have received the start of this stroke after it cleared.
        if (current) send({ type: "cancel" });
        current = null;
        peers.clear();
        dropPen();
        commit(message);
        break;
      case "share":
      case "screen":
        // A resize changes neither the frozen picture nor the gesture on it.
        if (frozen && message.type === "screen" && message.screen) {
          frozen = message.screen;
          break;
        }
        // What was under the pen and the fingers is not there any more, so their gestures end. A new
        // size keeps what the pen did; something else drops it.
        if (message.type === "screen" && message.screen) {
          // A color half picked is not taken from a picture that changed under the finger, nor does a
          // finger that has not moved yet leave a mark.
          liftPen(Boolean(pen?.sampling || pen?.held || pen?.tap || pen?.selection));
        } else {
          dropPen();
          // What a panel or a notice was about is gone.
          toolbar.dismiss();
        }
        dropTouches();
        share(message);
        break;
      default:
        commit(message);
    }
  });
}

/** Shows a change of the screen. `Picture::changes_since` in src/screen.rs writes the message. */
async function showChange(opened, data) {
  const [width, height, left, top] = new Uint16Array(data, 0, 4);
  const change = await createImageBitmap(new Blob([new Uint8Array(data, 8)], { type: "image/jpeg" }));
  // Sharing stopped or the tablet froze the previous picture during the decode.
  if (opened.readyState !== WebSocket.OPEN) {
    change.close();
    return;
  }
  const { canvas: surface } = background;
  const resized = surface.width !== width || surface.height !== height;
  if (resized) Object.assign(surface, { width, height });
  background.drawImage(change, left, top);
  // Smoothing spreads a picture pixel over its neighbours, so a few more are drawn around the change.
  const [perX, perY] = [screen[0] / width, screen[1] / height];
  const box = resized ? null : [
    (left - SMOOTHING_REACH) * perX, (top - SMOOTHING_REACH) * perY,
    (left + change.width + SMOOTHING_REACH) * perX, (top + change.height + SMOOTHING_REACH) * perY,
  ];
  change.close();
  present(box);
  if (!hasPicture) {
    hasPicture = true;
    refresh();
  }
  opened.send("shown");
}

async function keepAwake() {
  if (document.visibilityState === "visible") await navigator.wakeLock?.request("screen");
}

// A canvas doesn't wait for a font as the page does: texts traced before it arrived are traced again.
document.fonts.load(textFont(16)).finally(() => {
  lettered = true;
  forget();
  redraw();
});
new ResizeObserver(fit).observe(stage);
// Turning a phone by 180° swaps its safe areas: the canvas moves without changing size, so `fit` doesn't
// run. The next contact reads the box again, once the new margins apply.
window.screen.orientation?.addEventListener("change", () => (canvasBox = null));
// Opening a new pairing code in the same tab only changes the hash.
addEventListener("hashchange", () => location.reload());
document.addEventListener("visibilitychange", keepAwake);
canvas.addEventListener("contextrestored", () => {
  recoverStroke = "any";
  restorePicture();
});
finished.canvas.addEventListener("contextrestored", () => {
  recoverStroke = "any";
  redraw();
});
live.canvas.addEventListener("contextrestored", () => {
  recoverStroke = "any";
  sketched.stroke = null;
  if (primary()) present(sketch());
});
// The computer must not take a page in the background, which the system can cut off, for a lost one.
document.addEventListener("visibilitychange", () => {
  send({ type: document.hidden ? "away" : "back" });
  if (!document.hidden) {
    firstContact = true;
    recoverStroke = "any";
    restorePicture();
  }
  // Back without a connection: the wait to retry is long, and one begun in the background can hang.
  if (!document.hidden && !socket) startOver?.();
});
keepAwake();
setState("connecting", "Connecting…");
connect();
