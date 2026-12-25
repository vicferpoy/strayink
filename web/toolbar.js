// The dock and its panels: everything on the page that isn't the shared screen. It holds the current
// choice of tool, color and style, and never touches the canvas or the socket.

import { createText } from "./text.js";

/** Icons on a 24 unit grid. */
const ICONS = {
  pen: "M4 20l1.2-5L16 4.2q2-2 4 .1t-.2 4L9 19Z M14.5 5.7l3.8 3.8 M5.2 15 9 19",
  fineliner: "M3 21l4-4m-1-2 3 3 3-2L21 7l-4-4-9 9Z M14 6l4 4",
  marker: "m4 15 5 5L21 8l-5-5Z M5 16l-2 5 5-2M12 7l5 5",
  highlighter: "M8 17l-2 3H2l4-5m0 0 2-4 9-9 5 5-9 9-4 2Zm2-4 5 5M13 21h9",
  brush: "M9 14C4 12 6 19 2 20q10 2 9-4Zm0-1Q13 6 21 3q-3 8-10 12",
  calligraphy: "M4 20 7 9 19 3 21 5 15 17ZM4 20l7-7m1-1 1-1",
  dashed: "M3 19l3-3m3-3 3-3m3-3 4-4",
  neon: "M3 16C8 3 12 23 21 8M11 6V3M5 7 3 5m14 1 2-3m-6 15v3",
  line: "M4 20 20 4",
  arrow: "M4 20 20 4M7.5 4H20v12.5",
  doublearrow: "M4 20 20 4M11 4h9v9M4 11v9h9",
  elbow: "M4 20v-9q0-4 4-4h12m-5-5 5 5-5 5",
  rectangle: "M3 5h18v14H3Z",
  rounded: "M8 5h8q5 0 5 5v4q0 5-5 5H8q-5 0-5-5v-4q0-5 5-5Z",
  ellipse: "M21.5 12a9.5 7.5 0 1 1-19 0 9.5 7.5 0 1 1 19 0",
  triangle: "M12 3 22 20H2Z",
  diamond: "M12 2 22 12 12 22 2 12Z",
  star: "M12 2l3 6.4 7 1-5 5 1.2 7-6.2-3.3-6.2 3.3 1.2-7-5-5 7-1Z",
  bracket: "M8 3H4v18h4M16 3h4v18h-4",
  bubble: "M7 4h10q4 0 4 4v6q0 4-4 4h-6l-6 4v-4q-2-1-2-4V8q0-4 4-4Z",
  check: "M3 13l6 6L21 5",
  cross: "M5 5l14 14M5 19 19 5",
  text: "M5 7V4h14v3M12 4v16M9 20h6",
  number: "M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0M10 10l2.5-2v8M10 16h5",
  eraser: "m3 13 10-10q1-1 2 0l6 6q1 1 0 2l-9 9H8l-5-5q-1-1 0-2Zm4-4 8 8m-3 3h9",
  undo: "M9 5 3 11l6 6M3 11h11q7 0 7 8",
  redo: "M15 5l6 6-6 6m6-6H10q-7 0-7 8",
  finger: "M8 14V4.5a2 2 0 0 1 4 0V11a2 2 0 0 1 4 0v1a2 2 0 0 1 4 0v3q0 6-6 6-4 0-6-3l-3-5q1-2 3-1l1 1",
  clear: "M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15m-8 4v7m4-7v7",
  visibility: "M2 12q10-16 20 0-10 16-20 0Zm13 0a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  hide: "m3 3 18 18M9 5q8-2 13 7l-3 4M6 7l-4 5q6 9 14 6m-7-9a4 4 0 0 0 6 6",
  copy: "M9 10q0-2 2-2h8q2 0 2 2v9q0 2-2 2h-8q-2 0-2-2ZM15 8V5q0-2-2-2H5q-2 0-2 2v8q0 2 2 2h4",
  camera: "M4 7h3l2-3h6l2 3h3q2 0 2 2v9q0 2-2 2H4q-2 0-2-2V9q0-2 2-2Zm12 6a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
  full: "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5",
  exit: "M9 4v5H4m11-5v5h5M9 20v-5H4m11 5v-5h5",
  flip: "M3 7h18l-4-4M21 17H3l4 4",
  up: "M5 15l7-7 7 7",
  down: "M5 9l7 7 7-7",
  close: "M6 6l12 12M6 18 18 6",
  drop: "M5 16 15 6l3 3L8 19l-5 2ZM12 5l7 7m-4-5 4-4q2-2 3 1l-5 5",
  more: "M5 11.5v1m7-1v1m7-1v1",
};

/** Name, thickness in points with its range, and opacity in percent. */
const BRUSHES = {
  pen: { name: "Pen", width: 5, max: 24, opacity: 100 },
  fineliner: { name: "Fineliner", width: 2, max: 6, opacity: 100 },
  marker: { name: "Marker", width: 9, max: 32, opacity: 100 },
  highlighter: { name: "Highlighter", width: 24, max: 64, opacity: 34 },
  brush: { name: "Brush", width: 16, max: 48, opacity: 100 },
  calligraphy: { name: "Calligraphy", width: 12, max: 40, opacity: 100 },
  dashed: { name: "Dashed", width: 4, max: 16, opacity: 100 },
  neon: { name: "Neon", width: 3, max: 12, opacity: 100 },
};

const SHAPES = {
  line: "Line",
  arrow: "Arrow",
  doublearrow: "Double arrow",
  elbow: "Elbow arrow",
  rectangle: "Rectangle",
  rounded: "Rounded rectangle",
  ellipse: "Ellipse",
  triangle: "Triangle",
  diamond: "Diamond",
  star: "Star",
  bracket: "Bracket",
  bubble: "Bubble",
  check: "Check",
  cross: "Cross",
  number: "Number",
};

/** The colors one tap away in the dock while fewer than three others have been drawn with. */
const QUICK = [0xe5484d, 0x3788ff, 0xffc42d, 0x33b774];
const NAMES = { [0xe5484d]: "Red", [0x3788ff]: "Blue", [0xffc42d]: "Yellow", [0x33b774]: "Green" };
const RECENTS = 6;
const NOTICE_MS = 2500;
const HIDDEN_MS = 1800;
const HINT_MS = 480;
/** A panel that began to leave this long ago may still be on the screen. */
const LEAVING_MS = 250;
const SETTINGS = "strayink.toolbar";
const SAMPLE_HINT = "Tap screen to sample";
const PLACE_HINT = "Tap to place text";
const EASE = "cubic-bezier(0.2, 0, 0, 1)";

/** The grid of colors: hue columns and lightness rows in OKLCH, with grays in a last column. */
const HUES = [23, 46, 71, 97, 125, 151, 179, 202, 229, 254, 279, 306, 330, 350];
const COLUMNS = ["Red", "Orange", "Amber", "Yellow", "Lime", "Green", "Mint", "Cyan", "Sky", "Blue", "Indigo", "Violet", "Pink", "Rose", "Gray"];
const LIGHTNESS = [0.955, 0.892, 0.829, 0.762, 0.691, 0.628, 0.55, 0.47, 0.384, 0.292, 0.212];
const GRAYS = [255, 226, 200, 174, 151, 129, 106, 84, 63, 39, 0];
const MAX_CHROMA = 0.245;

/** Narrow, or as short as a phone on its side. style.css has the same query. */
const PHONE = "(width < 600px), (orientation: landscape) and (height <= 500px)";
/** Which columns and rows of the colors a grid shows. A phone's has cells that a finger can hit. */
const WHOLE_GRID = { columns: COLUMNS.map((_, column) => column), rows: LIGHTNESS.map((_, row) => row) };
const PHONE_GRID = { columns: [0, 1, 3, 5, 9, 11, 14], rows: [0, 2, 5, 6, 8, 10] };

const byId = (id) => document.getElementById(id);
const hex = (color) => `#${color.toString(16).padStart(6, "0").toUpperCase()}`;
const clamp = (value) => Math.min(Math.max(value, 0), 1);

function toColor(hue, saturation, value) {
  const channel = (n) => {
    const k = (n + hue / 60) % 6;
    return Math.round(255 * value * (1 - saturation * clamp(Math.min(k, 4 - k))));
  };
  return (channel(5) << 16) | (channel(3) << 8) | channel(1);
}

/** Hue, saturation and value of a color. A gray keeps the hue it is given. */
function toHsv(color, hue) {
  const [r, g, b] = [color >> 16, (color >> 8) & 255, color & 255].map((c) => c / 255);
  const value = Math.max(r, g, b);
  const range = value - Math.min(r, g, b);
  if (range) {
    const sector = value === r ? (g - b) / range + 6 : value === g ? (b - r) / range + 2 : (r - g) / range + 4;
    hue = (sector % 6) * 60;
  }
  return [hue, value ? range / value : 0, value];
}

const svg = (name) => `<svg data-icon="${name}" viewBox="0 0 24 24" aria-hidden="true"><path d="${ICONS[name]}"/></svg>`;

/**
 * The most colorful sRGB color of an OKLCH lightness and hue, up to `MAX_CHROMA`. Worked out here,
 * so that it is the same whatever the browser does with colors outside sRGB.
 */
function tone(lightness, hue) {
  const [a, b] = [Math.cos((hue * Math.PI) / 180), Math.sin((hue * Math.PI) / 180)];
  let [low, high, rgb] = [0, MAX_CHROMA, null];
  // The highest chroma that sRGB can show is found by halving.
  for (let step = 0; step < 14; step++) {
    const chroma = (low + high) / 2;
    const [l, m, s] = [[0.3963377774, 0.2158037573], [-0.1055613458, -0.0638541728], [-0.0894841775, -1.291485548]]
      .map(([p, q]) => (lightness + chroma * (p * a + q * b)) ** 3);
    const linear = [
      4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
      -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
      -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ];
    if (linear.every((part) => part >= 0 && part <= 1)) [low, rgb] = [chroma, linear];
    else high = chroma;
  }
  return rgb.reduce((color, part) => {
    const encoded = part <= 0.0031308 ? 12.92 * part : 1.055 * part ** (1 / 2.4) - 0.055;
    return color * 256 + Math.round(255 * encoded);
  }, 0);
}

/** The colors of the grid, row by row. The red of the logo takes the place of its neighbor. */
const TONES = LIGHTNESS.flatMap((lightness, row) => [
  ...HUES.map((hue, column) => (row === 5 && column === 0 ? 0xe5484d : tone(lightness, hue))),
  GRAYS[row] * 0x010101,
]);

/** Whether an ink is too dark to stand out from the panels by itself. */
function isDim(color) {
  const [r, g, b] = [color >> 16, (color >> 8) & 255, color & 255].map((c) => {
    const part = c / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  // Less than twice as light as the panels.
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.084;
}

function setIcon(element, name) {
  if (element.dataset.icon === name) return;
  element.dataset.icon = name;
  element.innerHTML = `<path d="${ICONS[name]}"/>`;
}

/** A short wave drawn the way each brush draws. */
function preview(tool) {
  // The nib of calligraphy shows where a stroke turns, so it gets twice as many turns.
  const waves = tool === "calligraphy" ? 2 : 1;
  const wave = Array.from({ length: 33 }, (_, n) => {
    const t = n / 32;
    return [6 + 88 * t, 13 - 6.5 * Math.sin(2 * Math.PI * waves * t), t];
  });
  const path = (points) => `M${points.map(([x, y]) => `${x.toFixed(1)} ${y.toFixed(1)}`).join("L")}`;
  const line = (width, extra = "") => `<path d="${path(wave)}" fill="none" stroke="currentColor" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round" ${extra}/>`;
  /** The area between the wave moved one way and the other. */
  const area = (offset) => {
    const edge = (side) => wave.map(([x, y, t]) => {
      const [dx, dy] = offset(t);
      return [x + side * dx, y + side * dy];
    });
    return `<path d="${path([...edge(1), ...edge(-1).reverse()])}Z" fill="currentColor"/>`;
  };
  const art = {
    pen: () => area((t) => [0, 0.8 + 1.8 * Math.sin(Math.PI * t)]),
    fineliner: () => line(1.5),
    marker: () => line(5),
    highlighter: () => line(13, `style="stroke-linecap:butt" opacity=".34"`),
    brush: () => area((t) => [0, 5.5 * Math.sin(Math.PI * t) ** 1.5]),
    calligraphy: () => area(() => [2.6, -2.6]),
    dashed: () => line(2.5, `stroke-dasharray="5 6"`),
    neon: () => line(10, `opacity=".18"`) + line(5.5, `opacity=".7"`)
      + line(2.2, `style="stroke: color-mix(in srgb, currentColor 45%, white)"`),
  };
  return `<svg class="preview" viewBox="0 0 100 26" aria-hidden="true">${art[tool]()}</svg>`;
}

/** The remembered settings, or the defaults if there are none or any of them can't be used. */
function load() {
  const within = (value, min, max) => Number.isInteger(value) && value >= min && value <= max;
  try {
    const saved = JSON.parse(localStorage.getItem(SETTINGS));
    const valid = Object.entries(BRUSHES).every(([tool, { max }]) =>
        within(saved.brushes[tool].width, 1, max) && within(saved.brushes[tool].opacity, 1, 100))
      && within(saved.shapeWidth, 1, Number(byId("shape-width").max))
      && ["outline", "tint", "solid"].includes(saved.fill)
      && typeof saved.constrain === "boolean"
      && typeof saved.right === "boolean"
      && saved.recents.every((color) => within(color, 0, 0xffffff));
    if (valid) return saved;
  } catch {
    // Nothing stored, storage that is blocked, or something of another shape.
  }
  return {
    brushes: Object.fromEntries(Object.entries(BRUSHES).map(([tool, { width, opacity }]) => [tool, { width, opacity }])),
    shapeWidth: 4,
    fill: "outline",
    constrain: false,
    recents: [],
    right: false,
  };
}

/**
 * Builds the toolbar. `actions` are what it asks of the page: `undo`, `redo`, `clear`,
 * `setVisible(visible)`, `setFingerDraws(draws)`, `copy`, `snapshot`, `resetZoom` and
 * `sample(callback)`, which calls back with the color of the next point of the screen the pen
 * touches, or is cancelled with `null`.
 */
export function createToolbar(actions) {
  const settings = load();
  const save = () => {
    try {
      localStorage.setItem(SETTINGS, JSON.stringify(settings));
    } catch {
      // Blocked storage only loses what would be remembered.
    }
  };

  let tool = "pen";
  let brush = "pen";
  let shape = "arrow";
  let color = QUICK[0];
  let hsv = toHsv(color, 0);
  let sampling = false;
  let noticeTimer = 0;
  const phone = matchMedia(PHONE);
  /** The colors of the grid as it is shown, row by row, and how many there are in a row. */
  let tones = TONES;
  let across = COLUMNS.length;
  /** The cell of the grid the cursor was last put on. Some colors are in it twice. */
  let cell = 0;
  /** The drag going on in the color panel, and what to go back to if it is cancelled. */
  let held = null;
  const state = { canUndo: false, canRedo: false, empty: true, visible: true, zoom: 1, connected: false, latency: null, snapshots: 0, penDevice: false, fingerChosen: false };

  const dock = byId("dock");
  const panels = [...document.querySelectorAll(".panel")];
  const openPanel = () => panels.find((panel) => panel.matches(":popover-open"));
  const closePanel = () => openPanel()?.hidePopover();
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const animate = (element, frames, duration) => {
    if (!still.matches) element.animate(frames, { duration, easing: EASE });
  };

  for (const icon of document.querySelectorAll("svg[data-icon]")) {
    icon.setAttribute("viewBox", "0 0 24 24");
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = `<path d="${ICONS[icon.dataset.icon]}"/>`;
  }

  // ---- Notices and hints ---------------------------------------------------

  /** Whether a pen is on the screen. What comes up meanwhile waits, unseen, until it lifts. */
  let penDown = false;
  /** When the last panel began to leave. */
  let panelLeft = -Infinity;
  const holdBack = () => {
    if (penDown) document.body.classList.add("contact");
  };

  /** Whether the notice on show goes away by itself. */
  let passing = false;

  /** What the next tap is for, said while nothing else is: to sample, or to place a note that waits. */
  const waiting = () => (!state.connected ? "" : sampling ? SAMPLE_HINT : placing() ? PLACE_HINT : "");

  /** Shows `text` for `ms`, or until something else takes its place if `ms` is zero. An empty one
   * leaves the hint of the next tap, if there is one. */
  function notify(text, ms = NOTICE_MS) {
    const notice = byId("notice");
    clearTimeout(noticeTimer);
    passing = Boolean(text && ms);
    if (passing) noticeTimer = setTimeout(() => notify("", 0), ms);
    const shown = text || waiting();
    if (shown) holdBack();
    // A hint that is already there doesn't arrive again.
    if (!text && notice.textContent === shown) return;
    // An empty notice has no box, so nothing lies over the canvas.
    notice.replaceChildren(...(shown ? [Object.assign(document.createElement("span"), { textContent: shown })] : []));
  }

  /** Shows the hint that is due, or takes away one that isn't, without cutting a notice short. */
  const rehint = () => {
    if (!passing) notify("", 0);
  };

  /** Says to screen readers what the eye already sees. */
  const announce = (text) => (byId("spoken").textContent = text);

  const tip = byId("tip");
  /** What the mouse, the hovering pen or the keyboard rests on. */
  let hinted = null;
  let tipTimer = 0;

  function hideTip() {
    clearTimeout(tipTimer);
    hinted = null;
    if (tip.matches(":popover-open")) tip.hidePopover();
  }

  function showTip() {
    // Not for what is gone by now, nor over the panel a button has just opened.
    if (!hinted.checkVisibility({ visibilityProperty: true })
      || byId(hinted.getAttribute("popovertarget"))?.matches(":popover-open")) return;
    holdBack();
    tip.textContent = hinted.dataset.tip;
    tip.showPopover();
    const box = hinted.getBoundingClientRect();
    const left = Math.min(box.left + (box.width - tip.offsetWidth) / 2, innerWidth - tip.offsetWidth - 6);
    const below = box.bottom + 7;
    tip.style.left = `${Math.max(left, 6)}px`;
    tip.style.top = `${below + tip.offsetHeight + 6 < innerHeight ? below : box.top - tip.offsetHeight - 7}px`;
  }

  function hint(event) {
    const target = event.target.closest("[data-tip]");
    if (target === hinted) return;
    hideTip();
    // Touch has no hover, and a press is not a rest.
    if (!target || target.disabled || event.pointerType === "touch" || event.buttons) return;
    if (event.type === "focusin" && !target.matches(":focus-visible")) return;
    hinted = target;
    tipTimer = setTimeout(showTip, HINT_MS);
  }

  document.addEventListener("pointerover", hint);
  document.addEventListener("focusin", hint);
  document.addEventListener("pointerout", ({ relatedTarget }) => {
    if (!hinted?.contains(relatedTarget)) hideTip();
  });
  for (const type of ["pointerdown", "keydown", "focusout", "scroll"]) document.addEventListener(type, hideTip, true);
  addEventListener("blur", hideTip);

  function cancelSampling() {
    if (!sampling) return;
    sampling = false;
    actions.sample(null);
    notify("");
  }

  // ---- Tool and color ------------------------------------------------------

  /** The panel of the text tool. Closing it with a note chooses the tool that places it. */
  const text = createText();
  /** Whether a text is waiting for the tap that places it. */
  const placing = () => tool === "text" && Boolean(text.note().text);

  function selectTool(next) {
    const left = placing() && next !== "text";
    tool = next;
    if (tool in BRUSHES) brush = tool;
    else if (tool in SHAPES) shape = tool;
    // A hint about the tool that is being left goes with it.
    if (left) notify("");
    renderStyle();
  }

  /** `keepHsv` while the custom color controls set it, as several of their positions make one color. */
  function selectColor(next, keepHsv = false) {
    color = next;
    if (!keepHsv) hsv = toHsv(color, hsv[0]);
    if (tool === "eraser") tool = brush;
    renderStyle();
  }

  // ---- Rendering -----------------------------------------------------------

  function press(element, pressed) {
    element.ariaPressed = String(pressed);
  }

  /** Names a control, and says what its hint reads, if not the name. */
  function label(element, name, hint = name) {
    element.ariaLabel = name;
    element.dataset.tip = hint;
  }

  function slider(input, value, text) {
    input.value = value;
    input.style.setProperty("--filled", `${((value - input.min) / (input.max - input.min)) * 100}%`);
    input.ariaValueText = text;
    input.nextElementSibling.textContent = text;
  }

  /** Shows the current choice. */
  function renderStyle() {
    document.documentElement.style.setProperty("--ink", hex(color));
    document.documentElement.classList.toggle("dim-ink", isDim(color));

    const [brushes, shapes] = [byId("brushes"), byId("shapes")];
    label(brushes, `Brushes, ${BRUSHES[brush].name}`, "Brushes");
    label(shapes, `Shapes, ${SHAPES[shape]}`, "Shapes");
    setIcon(brushes.firstElementChild, brush);
    setIcon(shapes.firstElementChild, shape);
    press(brushes, tool in BRUSHES);
    press(shapes, tool in SHAPES);
    press(byId("text"), tool === "text");
    press(byId("eraser"), tool === "eraser");

    label(byId("current-color"), `Color, ${hex(color)}`, "Color");
    // The colors last drawn with, then the usual ones, without the one in use.
    const others = [...new Set([...settings.recents, ...QUICK])].filter((other) => other !== color);
    for (const [index, button] of dock.querySelectorAll(".quick").entries()) {
      button.value = others[index];
      button.style.setProperty("--swatch", hex(others[index]));
      label(button, NAMES[others[index]] ?? hex(others[index]));
    }

    const expand = byId("expand");
    setIcon(expand.firstElementChild, tool);
    const name = { eraser: "Eraser", text: "Text" }[tool] ?? BRUSHES[tool]?.name ?? SHAPES[tool];
    label(expand, `Expand toolbar, ${name}, ${hex(color)}`, "Expand toolbar");

    for (const item of document.querySelectorAll("[data-tool]")) press(item, item.dataset.tool === tool);

    const { width, opacity } = settings.brushes[brush];
    byId("brush-width").max = BRUSHES[brush].max;
    slider(byId("brush-width"), width, `${width} pt`);
    slider(byId("brush-opacity"), opacity, `${opacity}%`);
    slider(byId("shape-width"), settings.shapeWidth, `${settings.shapeWidth} pt`);
    for (const item of document.querySelectorAll("[data-fill]")) press(item, item.dataset.fill === settings.fill);
    byId("constrain").ariaChecked = String(settings.constrain);

    for (const item of byId("recents").children) press(item, Number(item.value) === color);
    renderCursor();
    const [hue, saturation, value] = hsv;
    const area = byId("area");
    area.style.setProperty("--hue", hue);
    area.style.setProperty("--x", saturation);
    area.style.setProperty("--y", 1 - value);
    area.ariaValueNow = Math.round(saturation * 100);
    area.ariaValueText = `Saturation ${Math.round(saturation * 100)}%, brightness ${Math.round(value * 100)}%`;
    slider(byId("hue"), Math.round(hue) % 360, `${Math.round(hue) % 360}°`);
    byId("hue").style.setProperty("--hue", hue);
    // Not while it is typed in, so it keeps what was typed.
    if (document.activeElement !== byId("hex")) byId("hex").value = hex(color);
  }

  /** Marks the color in the grid, if it is one of its own. */
  function renderCursor() {
    const grid = byId("palette");
    const index = tones[cell] === color ? cell : tones.indexOf(color);
    const found = byId(`tone-${index}`);
    grid.querySelector("[aria-selected]")?.removeAttribute("aria-selected");
    byId("cursor").hidden = !found;
    if (!found) {
      grid.removeAttribute("aria-activedescendant");
      return;
    }
    cell = index;
    found.ariaSelected = "true";
    grid.setAttribute("aria-activedescendant", found.id);
    byId("cursor").style.transform = `translate(${(index % across) * 100}%, ${Math.floor(index / across) * 100}%)`;
  }

  function renderRecents() {
    byId("recents").replaceChildren(...settings.recents.map(swatch));
    renderStyle();
  }

  /** Shows what the page says about the drawing, the view and the connection. */
  function renderState() {
    const { canUndo, canRedo, empty, visible, zoom, connected, latency, snapshots, penDevice, fingerChosen } = state;
    // Without a pen a finger draws anyway.
    byId("finger-draw").hidden = !penDevice;
    byId("finger-draw").ariaChecked = String(fingerChosen);
    byId("undo").disabled = !canUndo;
    byId("redo").disabled = !canRedo;
    byId("clear").disabled = empty;
    // The figure stops at 99 to keep its room. The name has the exact one.
    const snapshot = "Snapshot";
    label(byId("snapshot"), snapshots ? `${snapshot}, ${snapshots} saved` : snapshot, snapshot);
    byId("snapshot-count").textContent = snapshots ? (snapshots > 99 ? "99+" : snapshots) : "";

    const visibility = byId("visibility");
    visibility.classList.toggle("off", !visible);
    label(visibility, visible ? "Hide ink on computer" : "Show ink on computer");
    setIcon(visibility.firstElementChild, visible ? "visibility" : "hide");

    const zoomed = zoom > 1;
    // Resetting the zoom hides its button. If it had the focus, what takes its place gets it.
    const orphaned = !zoomed && document.activeElement === byId("zoom");
    byId("zoom").hidden = !zoomed;
    byId("fullscreen").hidden = zoomed;
    if (orphaned) {
      // A narrow phone has full screen in "More", not in the toolbar.
      const full = byId("fullscreen");
      const next = dock.classList.contains("collapsed") ? "expand" : full.checkVisibility() && !full.disabled ? "fullscreen" : "more";
      byId(next).focus();
    }
    const percent = `${Math.max(Math.round(zoom * 100), 101)}%`;
    byId("zoom-level").textContent = percent;
    byId("zoom").ariaLabel = `Zoom ${percent}, reset zoom`;

    byId("latency").textContent = latency === null ? "" : `${latency} ms`;
    byId("latency").ariaLabel = latency === null ? "" : `${latency} milliseconds round trip`;
    if (!connected) {
      closePanel();
      cancelSampling();
      notify("");
      hideTip();
    }
  }

  // ---- Panels --------------------------------------------------------------

  function element(markup) {
    const template = document.createElement("template");
    template.innerHTML = markup.trim();
    return template.content.firstElementChild;
  }

  function swatch(value) {
    const button = element(`<button type="button" class="swatch"><span class="dot"></span></button>`);
    button.value = value;
    button.style.setProperty("--swatch", hex(value));
    button.ariaLabel = NAMES[value] ? `${NAMES[value]}, ${hex(value)}` : hex(value);
    button.addEventListener("click", () => {
      // Closing first cancels a drag still going on, which would otherwise undo the choice.
      closePanel();
      selectColor(value);
    });
    return button;
  }

  function buildGrid() {
    const { columns, rows } = phone.matches ? PHONE_GRID : WHOLE_GRID;
    const grid = byId("palette");
    across = columns.length;
    tones = rows.flatMap((row) => columns.map((column) => TONES[row * COLUMNS.length + column]));
    cell = Math.max(tones.indexOf(color), 0);
    grid.style.setProperty("--columns", across);
    grid.style.setProperty("--rows", rows.length);
    for (const row of grid.querySelectorAll('[role="row"]')) row.remove();
    grid.insertAdjacentHTML("afterbegin", rows.map((_, row) => `<div role="row">${columns.map((column, at) => {
      const value = hex(tones[row * across + at]);
      return `<div role="gridcell" id="tone-${row * across + at}" aria-label="${COLUMNS[column]}, ${row + 1} of ${rows.length}, ${value}" style="background: ${value}"></div>`;
    }).join("")}</div>`).join(""));
  }
  byId("brush-list").replaceChildren(...Object.entries(BRUSHES).map(([id, { name }]) =>
    element(`<button type="button" data-tool="${id}">${svg(id)}<span><span>${name}</span>${preview(id)}</span></button>`)));
  byId("shape-list").replaceChildren(...Object.entries(SHAPES).map(([id, name]) =>
    element(`<button type="button" data-tool="${id}" aria-label="${name}" data-tip="${name}">${svg(id)}</button>`)));
  for (const item of document.querySelectorAll("[data-tool]")) {
    item.addEventListener("click", () => {
      selectTool(item.dataset.tool);
      closePanel();
    });
  }

  for (const panel of panels) {
    const opener = dock.querySelector(`[popovertarget="${panel.id}"]`);
    opener.setAttribute("aria-controls", panel.id);
    panel.addEventListener("beforetoggle", ({ newState }) => {
      hideTip();
      // A panel that closes under a drag cancels it.
      if (newState !== "open") {
        panelLeft = performance.now();
        cancelDrag();
        // However it closes, the next tap places the note in it. Cancel has emptied it by then.
        if (panel.id === "text-panel") {
          if (text.note().text) selectTool("text");
          rehint();
        }
        return;
      }
      holdBack();
      place(panel, opener);
      if (panel.id === "color-panel") byId("hex").value = hex(color);
    });
    // Opened with the keyboard, the panel takes the focus and keeps it until it closes.
    opener.addEventListener("click", ({ detail }) => {
      if (detail === 0) {
        requestAnimationFrame(() => (panel.querySelector('#palette, textarea, [aria-pressed="true"]') ?? panel.querySelector("button")).focus());
      }
    });
    panel.addEventListener("keydown", (event) => {
      if (event.key !== "Tab") return;
      const stops = [...panel.querySelectorAll("button, input, textarea, [tabindex]")].filter((stop) => stop.checkVisibility() && !stop.disabled);
      const next = stops.indexOf(document.activeElement) + (event.shiftKey ? -1 : 1);
      event.preventDefault();
      stops.at(next % stops.length).focus();
    });
  }

  /**
   * Puts a panel under its button, as far as the dock and then the window allow. It grows out of
   * that button.
   */
  function place(panel, opener) {
    const box = dock.getBoundingClientRect();
    // A collapsed toolbar doesn't show the button.
    const trigger = (opener.checkVisibility() ? opener : dock).getBoundingClientRect();
    const width = Math.min(parseFloat(getComputedStyle(panel).getPropertyValue("--panel-width")), innerWidth - 16);
    const anchor = trigger.left + trigger.width / 2;
    const within = Math.max(box.left, Math.min(anchor - width / 2, box.right - width));
    const left = Math.max(8, Math.min(within, innerWidth - width - 8));
    panel.style.setProperty("--left", `${left}px`);
    panel.style.setProperty("--pivot", `${anchor - left}px`);
    panel.style.setProperty("--top", `${box.bottom + 9}px`);
  }

  // Not on `resize`: the page only moves the dock once the screen's area has its new size.
  new ResizeObserver(() => {
    const panel = openPanel();
    if (panel) place(panel, dock.querySelector(`[popovertarget="${panel.id}"]`));
    // `place` knows nothing of a keyboard over the panel.
    text.lift();
  }).observe(document.querySelector("main"));

  // ---- Dock ----------------------------------------------------------------

  // Whatever else is chosen ends the wait for a sample.
  dock.addEventListener("click", cancelSampling, true);

  byId("brushes").addEventListener("click", () => selectTool(brush));
  byId("shapes").addEventListener("click", () => selectTool(shape));
  byId("eraser").addEventListener("click", () => selectTool("eraser"));
  for (const button of dock.querySelectorAll(".quick")) {
    button.addEventListener("click", () => selectColor(Number(button.value)));
  }
  byId("undo").addEventListener("click", () => actions.undo());
  byId("redo").addEventListener("click", () => actions.redo());
  byId("clear").addEventListener("click", () => {
    actions.clear();
    announce("Ink cleared");
  });
  byId("visibility").addEventListener("click", () => actions.setVisible(!state.visible));
  byId("finger-draw").addEventListener("click", () => actions.setFingerDraws(!state.fingerChosen));
  byId("copy").addEventListener("click", () => actions.copy());
  byId("snapshot").addEventListener("click", () => actions.snapshot());
  byId("zoom").addEventListener("click", () => actions.resetZoom());

  /** The toolbar comes down into its new shape. */
  const settle = () => animate(dock, [{ opacity: 0.7, transform: "translateY(-5px)" }, { opacity: 1, transform: "none" }], 180);

  // On a phone collapsing is in "More", and on a narrow one so is Copy while the zoom button has its place.
  byId("copy-row").addEventListener("click", () => {
    closePanel();
    byId("copy").click();
  });
  for (const button of [byId("collapse"), byId("collapse-row"), byId("expand")]) {
    button.addEventListener("click", ({ detail }) => {
      closePanel();
      const collapsed = dock.classList.toggle("collapsed");
      settle();
      // The button that was pressed is gone, so the keyboard goes on from the one that undoes it.
      if (detail === 0) byId(collapsed ? "expand" : phone.matches ? "more" : "collapse").focus();
    });
  }

  // The drawing tools are at the left until moved to the right, for the other hand. The order of the
  // document changes with them, so the keyboard walks what the eye sees.
  const rows = [...dock.querySelectorAll(".row")];
  const between = dock.querySelector(".between");
  const [tools, toolsRule, colors, historyRule, history] = rows[0].children;
  const [capture, viewRule, view] = rows[1].children;
  const twoRows = matchMedia("(width <= 980px) and (height > 500px), (width < 700px), (orientation: portrait)");
  function arrange() {
    const order = (items) => (settings.right ? items.toReversed() : items);
    // On a phone undo, redo and clear go with the actions, so that each half fits in a row.
    const [drawing, acting] = phone.matches
      ? [[tools, toolsRule, colors], [history, historyRule, capture, viewRule, view]]
      : [[tools, toolsRule, colors, historyRule, history], [capture, viewRule, view]];
    rows[0].append(...order(drawing));
    rows[1].append(...order(acting));
    // In a single line the groups of actions change sides with the drawing ones too.
    dock.append(...(settings.right && !twoRows.matches ? [rows[1], between, rows[0]] : [rows[0], between, rows[1]]));
    byId("swap").lastElementChild.textContent = `Move tools ${settings.right ? "left" : "right"}`;
  }
  twoRows.addEventListener("change", arrange);
  phone.addEventListener("change", () => {
    cancelDrag();
    arrange();
    buildGrid();
    renderStyle();
  });
  byId("swap").addEventListener("click", () => {
    settings.right = !settings.right;
    save();
    arrange();
    settle();
    closePanel();
  });

  // ---- Full screen ---------------------------------------------------------

  function renderFullscreen() {
    const on = Boolean(document.fullscreenElement);
    const text = !document.fullscreenEnabled ? "Full screen unavailable" : on ? "Exit full screen" : "Full screen";
    for (const button of [byId("fullscreen"), byId("fullscreen-row")]) {
      button.disabled = !document.fullscreenEnabled;
      setIcon(button.firstElementChild, on ? "exit" : "full");
    }
    label(byId("fullscreen"), text);
    byId("fullscreen-row").lastElementChild.textContent = text;
  }

  for (const button of [byId("fullscreen"), byId("fullscreen-row")]) {
    button.addEventListener("click", () => {
      closePanel();
      const change = document.fullscreenElement ? document.exitFullscreen() : document.documentElement.requestFullscreen();
      change.catch(() => notify("Full screen unavailable"));
    });
  }
  document.addEventListener("fullscreenchange", renderFullscreen);

  // ---- Settings in the panels ----------------------------------------------

  function change(update) {
    update();
    save();
    renderStyle();
  }

  byId("brush-width").addEventListener("input", ({ target }) => change(() => (settings.brushes[brush].width = Number(target.value))));
  byId("brush-opacity").addEventListener("input", ({ target }) => change(() => (settings.brushes[brush].opacity = Number(target.value))));
  byId("shape-width").addEventListener("input", ({ target }) => change(() => (settings.shapeWidth = Number(target.value))));
  for (const item of document.querySelectorAll("[data-fill]")) {
    item.addEventListener("click", () => change(() => (settings.fill = item.dataset.fill)));
  }
  byId("constrain").addEventListener("click", () => change(() => (settings.constrain = !settings.constrain)));

  // ---- Color panel ---------------------------------------------------------

  function pick(hue, saturation, value) {
    hsv = [hue, saturation, value];
    selectColor(toColor(...hsv), true);
  }

  /** Where a pointer is in an element, from 0 to 1 each way. */
  function within(element, { clientX, clientY }) {
    const box = element.getBoundingClientRect();
    return [clamp((clientX - box.left) / box.width), clamp((clientY - box.top) / box.height), box];
  }

  function endDrag() {
    held = null;
    byId("probe").hidden = true;
  }

  function cancelDrag() {
    if (!held) return;
    ({ tool, color, hsv } = held);
    endDrag();
    renderStyle();
  }

  /**
   * Picks with `at` while a contact is down on `element`. A touch that comes meanwhile is ignored,
   * and a pen or the mouse cancels what is held and takes over, as that may be a resting palm.
   */
  function draggable(element, at) {
    element.addEventListener("pointerdown", (event) => {
      if (event.button !== 0 || (held && event.pointerType === "touch")) return;
      cancelDrag();
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      // A drag alone doesn't take the focus, and the hex field would keep showing the old color.
      element.focus({ preventScroll: true });
      held = { pointer: event.pointerId, element, tool, color, hsv };
      at(event);
    });
    element.addEventListener("pointermove", (event) => {
      if (held?.element === element && held.pointer === event.pointerId) at(event);
    });
    element.addEventListener("pointerup", (event) => {
      if (held?.pointer === event.pointerId) endDrag();
    });
    for (const type of ["pointercancel", "lostpointercapture"]) {
      element.addEventListener(type, (event) => {
        if (held?.pointer === event.pointerId) cancelDrag();
      });
    }
  }

  const area = byId("area");
  draggable(area, (event) => {
    const [x, y] = within(area, event);
    pick(hsv[0], x, 1 - y);
  });
  area.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
    if (!step) return;
    event.preventDefault();
    pick(hsv[0], clamp(hsv[1] + step[0] / 100), clamp(hsv[2] + step[1] / 100));
  });
  byId("hue").addEventListener("input", ({ target }) => pick(Number(target.value), hsv[1], hsv[2]));

  const grid = byId("palette");
  draggable(grid, (event) => {
    const [x, y, box] = within(grid, event);
    const down = tones.length / across;
    const [column, row] = [Math.min(Math.floor(x * across), across - 1), Math.min(Math.floor(y * down), down - 1)];
    cell = row * across + column;
    // A large sample of the color, above the finger that covers its cell, or below it at the top.
    const probe = byId("probe");
    probe.hidden = false;
    const middle = [((column + 0.5) * box.width) / across, ((row + 0.5) * box.height) / down];
    const left = Math.min(Math.max(middle[0] - 33, 0), box.width - 66);
    probe.style.transform = `translate(${Math.round(left)}px, ${Math.round(middle[1] + (middle[1] < 110 ? 42 : -108))}px)`;
    selectColor(tones[cell]);
  });
  grid.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      // Or the same key press would reach the button that gets the focus back.
      event.preventDefault();
      closePanel();
      return;
    }
    const column = cell % across;
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -across, ArrowDown: across, Home: -column, End: across - 1 - column }[event.key];
    if (step === undefined) return;
    event.preventDefault();
    // Past an edge the cursor stays where it is.
    if (tones[cell + step] === undefined) return;
    cell += step;
    selectColor(tones[cell]);
  });

  const field = byId("hex");
  const typed = () => /^#?([0-9a-f]{6})$/i.exec(field.value.trim())?.[1];
  field.addEventListener("input", () => {
    const digits = typed();
    field.ariaInvalid = String(!digits);
    if (digits) selectColor(parseInt(digits, 16));
  });
  field.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || !typed()) return;
    // Or the same key press would reach the button that gets the focus back, and open the panel again.
    event.preventDefault();
    closePanel();
  });
  field.addEventListener("blur", () => {
    field.value = hex(color);
    field.ariaInvalid = "false";
  });

  byId("sample").addEventListener("click", () => {
    closePanel();
    sampling = true;
    notify(SAMPLE_HINT, 0);
    actions.sample((sampled) => {
      sampling = false;
      selectColor(sampled);
      notify("");
      announce(`Sampled ${hex(sampled)}`);
    });
  });

  // ---- Keyboard ------------------------------------------------------------

  document.addEventListener("keydown", (event) => {
    if (!state.connected) return;
    if (event.key === "Escape") cancelSampling();
    if (event.target.matches('input[type="text"], textarea')) return;
    const command = event.ctrlKey || event.metaKey;
    if (command && event.key.toLowerCase() === "z") {
      event.preventDefault();
      byId(event.shiftKey ? "redo" : "undo").click();
    } else if (event.key === "0" && !command && !event.altKey) {
      actions.resetZoom();
    }
  });

  // ---- Pen -----------------------------------------------------------------

  // What `contact` took away may come back once the pen lifts.
  for (const type of ["pointerup", "pointercancel"]) {
    addEventListener(type, (event) => {
      if (event.pointerType === "touch") return;
      penDown = false;
      document.body.classList.remove("contact");
    }, true);
  }

  /** Gets panels, notices and hints out of the way. */
  function dismiss() {
    hideTip();
    closePanel();
    // A touch beside the picture samples and places nothing, so its hint stays until something does.
    notify("");
  }

  /**
   * `dismiss` for a touch on the picture. A note written in its panel is kept for the next tap to
   * place. Says which panel that closed: `"note"`, the one with a note, `"other"` or `null`.
   */
  function moveAside() {
    const open = openPanel();
    const note = open?.id === "text-panel" && Boolean(text.note().text);
    dismiss();
    if (note) return "note";
    return open ? "other" : null;
  }

  arrange();
  buildGrid();
  renderFullscreen();
  renderRecents();
  renderState();

  return {
    /** How the next stroke looks. */
    style() {
      if (tool in BRUSHES) {
        const { width, opacity } = settings.brushes[tool];
        return { tool, color, width, opacity: opacity / 100, fill: "outline" };
      }
      if (tool === "text") return { tool, color, ...text.note() };
      return { tool, color, width: settings.shapeWidth, opacity: 1, fill: settings.fill };
    },
    /** Takes the text that has just been placed, ready for the next one. */
    placed() {
      text.clear();
      notify("");
      this.used(color);
    },
    /** Asks for a text to place. */
    write: () => text.open(),
    /** Takes back a placed text that was lost, to be placed again. */
    restore(value) {
      text.restore(value);
      rehint();
    },
    /** Whether shapes snap without holding the pen still. */
    constrain: () => settings.constrain,
    update(changes) {
      if (Object.entries(changes).every(([key, value]) => state[key] === value)) return;
      const { visible: shown, snapshots: taken, connected } = state;
      Object.assign(state, changes);
      renderState();
      if (!connected && state.connected) rehint();
      // Not for the count a tablet finds when it joins.
      if (connected && state.snapshots > taken) {
        animate(byId("snapshot-count"), [{ opacity: 0, transform: "translateY(6px)" }, { opacity: 1, transform: "none" }], 200);
      }
      if (state.visible === shown) return;
      animate(byId("visibility").firstElementChild, [{ transform: "scale(0.7)" }, { transform: "none" }], 160);
      // Said for a moment, as the crossed eye says it from then on.
      if (state.connected) notify(state.visible ? "" : "Ink hidden on computer", HIDDEN_MS);
    },
    notify,
    dismiss,
    panelOpen: () => Boolean(openPanel()),
    /** For a finger that draws, as it lands: what lies over the canvas goes. Says what `contact` does. */
    touch: moveAside,
    /**
     * For a pen that touches the screen: what lies over the canvas is gone at once, also what was
     * on its way out, and stays gone until the pen lifts. Says which panel that closed: `"note"`, the
     * one with a note to place, `"other"` or `null`.
     */
    contact() {
      penDown = true;
      // With nothing over the canvas, nothing is touched: any change would delay the stroke's start.
      // A hint is already gone, as any press takes it.
      if (!openPanel() && !byId("notice").firstChild && performance.now() - panelLeft > LEAVING_MS) return null;
      holdBack();
      return moveAside();
    },
    /** Remembers a color something was drawn with. */
    used(drawn) {
      if (settings.recents[0] === drawn) return;
      settings.recents = [drawn, ...settings.recents.filter((recent) => recent !== drawn)].slice(0, RECENTS);
      save();
      renderRecents();
    },
  };
}
