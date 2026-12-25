// The dock and its panels: everything on the page that isn't the shared screen. It holds the current
// choice of tool, color and style, and never touches the canvas or the socket.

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
  number: "M21.5 12a9.5 9.5 0 1 1-19 0 9.5 9.5 0 1 1 19 0M10 10l2.5-2v8M10 16h5",
  eraser: "m3 13 10-10q1-1 2 0l6 6q1 1 0 2l-9 9H8l-5-5q-1-1 0-2Zm4-4 8 8m-3 3h9",
  undo: "M9 5 3 11l6 6M3 11h11q7 0 7 8",
  redo: "M15 5l6 6-6 6m6-6H10q-7 0-7 8",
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
  rounded: "Rounded",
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

const PALETTE = [
  0xe5484d, 0xff803b, 0xffc42d, 0x33b774, 0x3788ff, 0x965fff,
  0xff5fa3, 0xa96a49, 0x15bfbe, 0x173e92, 0x16171a, 0xffffff,
];
/** The colors one tap away in the dock, without the one in use. */
const QUICK = [0xe5484d, 0x3788ff, 0xffc42d, 0x33b774];
const RECENTS = 6;
const NOTICE_MS = 2500;
const SETTINGS = "inkpane.toolbar";
const SAMPLE_HINT = "Tap the shared screen to sample";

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
 * `setVisible(visible)`, `copy`, `snapshot`, `resetZoom` and `sample(callback)`, which calls back with the color of
 * the next point of the screen the pen touches, or is cancelled with `null`.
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
  const state = { canUndo: false, canRedo: false, empty: true, visible: true, zoom: 1, connected: false, latency: null, snapshots: 0 };

  const dock = byId("dock");
  const panels = [...document.querySelectorAll(".panel")];
  const openPanel = () => panels.find((panel) => panel.matches(":popover-open"));
  const closePanel = () => openPanel()?.hidePopover();

  for (const icon of document.querySelectorAll("svg[data-icon]")) {
    icon.setAttribute("viewBox", "0 0 24 24");
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = `<path d="${ICONS[icon.dataset.icon]}"/>`;
  }

  // ---- Notices -------------------------------------------------------------

  /** Shows `text` for `ms`, or until something else takes its place if `ms` is zero. */
  function notify(text, ms = NOTICE_MS) {
    const notice = byId("notice");
    clearTimeout(noticeTimer);
    // An empty notice has no box, so nothing lies over the canvas.
    notice.replaceChildren(...(text ? [Object.assign(document.createElement("span"), { textContent: text })] : []));
    if (text && ms) noticeTimer = setTimeout(notify, ms, "");
  }

  function cancelSampling() {
    if (!sampling) return;
    sampling = false;
    actions.sample(null);
    notify("");
  }

  // ---- Tool and color ------------------------------------------------------

  function selectTool(next) {
    tool = next;
    if (tool in BRUSHES) brush = tool;
    else if (tool in SHAPES) shape = tool;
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

  function label(element, text) {
    element.ariaLabel = element.title = text;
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

    const [brushes, shapes] = [byId("brushes"), byId("shapes")];
    label(brushes, `Brushes · ${BRUSHES[brush].name}`);
    label(shapes, `Shapes · ${SHAPES[shape]}`);
    setIcon(brushes.firstElementChild, brush);
    setIcon(shapes.firstElementChild, shape);
    press(brushes, tool in BRUSHES);
    press(shapes, tool in SHAPES);
    press(byId("eraser"), tool === "eraser");

    label(byId("current-color"), `Ink color · ${hex(color)}`);
    const others = QUICK.filter((quick) => quick !== color);
    for (const [index, button] of dock.querySelectorAll(".quick").entries()) {
      button.value = others[index];
      button.style.setProperty("--swatch", hex(others[index]));
      label(button, `Ink ${hex(others[index])}`);
    }

    const expand = byId("expand");
    setIcon(expand.firstElementChild, tool === "eraser" ? "eraser" : tool);
    const name = tool === "eraser" ? "Stroke eraser" : (BRUSHES[tool]?.name ?? SHAPES[tool]);
    label(expand, `Expand toolbar · ${name} · ${hex(color)}`);

    for (const item of document.querySelectorAll("[data-tool]")) press(item, item.dataset.tool === tool);
    byId("shape-name").textContent = `· ${SHAPES[shape]}`;

    const { width, opacity } = settings.brushes[brush];
    byId("brush-width").max = BRUSHES[brush].max;
    slider(byId("brush-width"), width, `${width} pt`);
    slider(byId("brush-opacity"), opacity, `${opacity}%`);
    slider(byId("shape-width"), settings.shapeWidth, `${settings.shapeWidth} pt`);
    for (const item of document.querySelectorAll("[data-fill]")) press(item, item.dataset.fill === settings.fill);
    press(byId("constrain"), settings.constrain);
    byId("constrain-state").textContent = settings.constrain ? "On" : "Off";

    for (const item of document.querySelectorAll("#color-panel .swatch")) press(item, Number(item.value) === color);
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

  function renderRecents() {
    byId("recent").hidden = !settings.recents.length;
    byId("recents").replaceChildren(...settings.recents.map(swatch));
    renderStyle();
  }

  /** Shows what the page says about the drawing, the view and the connection. */
  function renderState() {
    const { canUndo, canRedo, empty, visible, zoom, connected, latency, snapshots } = state;
    byId("undo").disabled = !canUndo;
    byId("redo").disabled = !canRedo;
    byId("clear").disabled = empty;
    label(byId("snapshot"), `Snapshot · Save and clear · ${snapshots} this session`);
    byId("snapshot-count").textContent = snapshots > 99 ? "99+" : snapshots;

    const visibility = byId("visibility");
    press(visibility, visible);
    label(visibility, visible ? "Hide drawing on computer" : "Show drawing on computer");
    setIcon(visibility.firstElementChild, visible ? "visibility" : "hide");
    byId("ink-state").textContent = visible ? "Ink visible" : "Ink hidden";

    const zoomed = zoom > 1;
    // Resetting the zoom hides its button. If it had the focus, what takes its place gets it.
    const orphaned = !zoomed && document.activeElement === byId("zoom");
    byId("zoom").hidden = !zoomed;
    byId("fullscreen").hidden = zoomed;
    if (orphaned) {
      const next = dock.classList.contains("collapsed") ? "expand" : byId("fullscreen").disabled ? "more" : "fullscreen";
      byId(next).focus();
    }
    byId("zoom-level").textContent = `${Math.max(Math.round(zoom * 100), 101)}%`;

    byId("latency").textContent = latency === null ? "" : `${latency} ms round trip`;
    if (!connected) {
      closePanel();
      cancelSampling();
      notify("");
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
    label(button, `Ink ${hex(value)}`);
    button.addEventListener("click", () => {
      selectColor(value);
      closePanel();
    });
    return button;
  }

  byId("palette").replaceChildren(...PALETTE.map(swatch));
  byId("brush-list").replaceChildren(...Object.entries(BRUSHES).map(([id, { name }]) =>
    element(`<button type="button" data-tool="${id}">${svg(id)}<span><span>${name}</span>${preview(id)}</span></button>`)));
  byId("shape-list").replaceChildren(...Object.entries(SHAPES).map(([id, name]) =>
    element(`<button type="button" data-tool="${id}" aria-label="${name}" title="${name}">${svg(id)}</button>`)));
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
      if (newState !== "open") return;
      place(panel, opener);
      if (panel.id === "color-panel") byId("hex").value = hex(color);
    });
    // Opened with the keyboard, the panel takes the focus and keeps it until it closes.
    opener.addEventListener("click", ({ detail }) => {
      if (detail === 0) {
        requestAnimationFrame(() => (panel.querySelector('[aria-pressed="true"]') ?? panel.querySelector("button")).focus());
      }
    });
    panel.addEventListener("keydown", (event) => {
      if (event.key !== "Tab") return;
      const stops = [...panel.querySelectorAll("button, input, [tabindex]")].filter((stop) => stop.checkVisibility() && !stop.disabled);
      const next = stops.indexOf(document.activeElement) + (event.shiftKey ? -1 : 1);
      event.preventDefault();
      stops.at(next % stops.length).focus();
    });
  }

  /** Puts a panel under its button, as far as the dock and then the window allow. */
  function place(panel, opener) {
    const box = dock.getBoundingClientRect();
    const trigger = opener.getBoundingClientRect();
    panel.style.setProperty("--anchor", `${trigger.left + trigger.width / 2}px`);
    panel.style.setProperty("--from", `${box.left}px`);
    panel.style.setProperty("--to", `${box.right}px`);
    panel.style.setProperty("--top", `${box.bottom + 9}px`);
  }

  // Not on `resize`: the page only moves the dock once the screen's area has its new size.
  new ResizeObserver(() => {
    const panel = openPanel();
    if (panel) place(panel, dock.querySelector(`[popovertarget="${panel.id}"]`));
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
  byId("undo").addEventListener("click", () => {
    notify("");
    actions.undo();
  });
  byId("redo").addEventListener("click", () => {
    notify("");
    actions.redo();
  });
  byId("clear").addEventListener("click", () => {
    actions.clear();
    notify("Drawing cleared · Undo to restore");
  });
  byId("visibility").addEventListener("click", () => actions.setVisible(!state.visible));
  byId("copy").addEventListener("click", () => actions.copy());
  byId("snapshot").addEventListener("click", () => actions.snapshot());
  byId("zoom").addEventListener("click", () => actions.resetZoom());

  for (const button of [byId("collapse"), byId("expand")]) {
    button.addEventListener("click", ({ detail }) => {
      const collapsed = dock.classList.toggle("collapsed");
      // The button that was pressed is gone, so the keyboard goes on from the one that undoes it.
      if (detail === 0) byId(collapsed ? "expand" : "collapse").focus();
    });
  }

  // The drawing tools are at the left until moved to the right, for the other hand. The order of the
  // document changes with them, so the keyboard walks what the eye sees.
  const rows = [...dock.querySelectorAll(".row")];
  const between = dock.querySelector(".between");
  const [drawing, acting] = rows.map((row) => [...row.children]);
  const twoRows = matchMedia("(width <= 980px), (orientation: portrait)");
  function arrange() {
    const order = (items) => (settings.right ? items.toReversed() : items);
    rows[0].append(...order(drawing));
    rows[1].append(...order(acting));
    // In a single line the groups of actions change sides with the drawing ones too.
    dock.append(...(settings.right && !twoRows.matches ? [rows[1], between, rows[0]] : [rows[0], between, rows[1]]));
    byId("swap").lastElementChild.textContent = `Move drawing tools ${settings.right ? "left" : "right"}`;
  }
  twoRows.addEventListener("change", arrange);
  byId("swap").addEventListener("click", () => {
    settings.right = !settings.right;
    save();
    arrange();
    closePanel();
  });

  // ---- Full screen ---------------------------------------------------------

  function renderFullscreen() {
    const on = Boolean(document.fullscreenElement);
    const text = !document.fullscreenEnabled ? "Full screen unavailable" : on ? "Exit full screen" : "Enter full screen";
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

  // ---- Custom color --------------------------------------------------------

  function pick(hue, saturation, value) {
    hsv = [hue, saturation, value];
    selectColor(toColor(...hsv), true);
  }

  const area = byId("area");
  function pickAt({ clientX, clientY }) {
    const box = area.getBoundingClientRect();
    pick(hsv[0], clamp((clientX - box.left) / box.width), 1 - clamp((clientY - box.top) / box.height));
  }
  /** The pointer that drags in the area. Any other one is ignored until it lifts. */
  let picking = null;
  area.addEventListener("pointerdown", (event) => {
    if (picking !== null) return;
    picking = event.pointerId;
    area.setPointerCapture(picking);
    // A drag alone doesn't take the focus, and the hex field would keep showing the old color.
    area.focus();
    pickAt(event);
  });
  area.addEventListener("pointermove", (event) => {
    if (event.pointerId === picking) pickAt(event);
  });
  area.addEventListener("lostpointercapture", (event) => {
    if (event.pointerId === picking) picking = null;
  });
  area.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[event.key];
    if (!step) return;
    event.preventDefault();
    pick(hsv[0], clamp(hsv[1] + step[0] / 100), clamp(hsv[2] + step[1] / 100));
  });
  byId("hue").addEventListener("input", ({ target }) => pick(Number(target.value), hsv[1], hsv[2]));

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
      notify(`Sampled ${hex(sampled)}`);
    });
  });

  // ---- Keyboard ------------------------------------------------------------

  document.addEventListener("keydown", (event) => {
    if (!state.connected) return;
    if (event.key === "Escape") cancelSampling();
    if (event.target.matches('input[type="text"]')) return;
    const command = event.ctrlKey || event.metaKey;
    if (command && event.key.toLowerCase() === "z") {
      event.preventDefault();
      byId(event.shiftKey ? "redo" : "undo").click();
    } else if (event.key === "0" && !command && !event.altKey) {
      actions.resetZoom();
    }
  });

  arrange();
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
      return { tool, color, width: settings.shapeWidth, opacity: 1, fill: settings.fill };
    },
    /** Whether shapes snap without holding the pen still. */
    constrain: () => settings.constrain,
    update(changes) {
      if (Object.entries(changes).every(([key, value]) => state[key] === value)) return;
      Object.assign(state, changes);
      renderState();
    },
    notify,
    /** Gets everything out of the way of a pen that touches the screen. */
    dismiss() {
      closePanel();
      // A touch beside the picture samples nothing, so the hint stays until something does.
      if (sampling) notify(SAMPLE_HINT, 0);
      else notify("");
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
