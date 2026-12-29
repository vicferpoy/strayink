// Geometry and painting of a stroke. src/paint.rs follows the same rules, in the same order and
// with the same names, so both can be compared line by line. Everything is computed in points of the
// computer screen and only converted to pixels to paint it.
import { TEXT_LINES } from "./text.js";

const BRUSHES = ["pen", "fineliner", "marker", "highlighter", "brush", "calligraphy", "dashed", "neon"];
/** Brushes that can be painted piece by piece while they are drawn, as long as they are opaque. */
const APPENDABLE = ["pen", "fineliner", "marker"];
const DIRECTIONAL = ["line", "arrow", "doublearrow", "elbow"];
const CLOSED = ["rectangle", "rounded", "ellipse", "triangle", "diamond", "star", "bubble"];

const ELLIPSE_SIDES = 96;
const QUADRATIC_STEPS = 12;
const BRUSH_STEP = 2;
const NEON_WIDTHS = [5, 2.5, 1];
const TINT_ALPHA = 0.24;
/** How far from the ink the eraser still touches it, in points. */
const ERASER_REACH = 4;
const TEXT_WEIGHT = 600;
/** From one line of a text to the next, in sizes. */
const TEXT_LINE = 1.25;
/** The contrasting edge that keeps a text readable over any picture, in sizes. */
const TEXT_EDGE = 1 / 12;
/** How far below the middle of its line the baseline is, in sizes: half the ascent minus the descent. */
const TEXT_BASELINE = 0.35;
/** The room a placed note keeps from the edges of the shared screen, in points. */
const NOTE_MARGIN = 12;
/** A line is no longer than this many ems, to read comfortably, nor squeezed below the other by an edge. */
const NOTE_WIDEST = 32;
const NOTE_NARROWEST = 16;
/** The computer's letters can come out this much wider than the ones measured here. */
const NOTE_SLACK = 1.02;
export const textFont = (size, bold) => `${bold ? 800 : TEXT_WEIGHT} ${size}px MuseoModerno, system-ui, sans-serif`;

/** The digits of number markers, on a grid 4 wide and 7 high. A `true` closes the line. */
const DIGITS = [
  [[[1, 0], [3, 0], [4, 1], [4, 6], [3, 7], [1, 7], [0, 6], [0, 1], true]],
  [[[0.5, 1.5], [2, 0], [2, 7]], [[0.5, 7], [3.5, 7]]],
  [[[0, 1], [1, 0], [3, 0], [4, 1], [4, 2.5], [0, 6], [0, 7], [4, 7]]],
  [[[0, 0], [4, 0], [2, 3], [3, 3], [4, 4], [4, 6], [3, 7], [0, 7]]],
  [[[3, 7], [3, 0], [0, 4], [0, 5], [4, 5]]],
  [[[4, 0], [0, 0], [0, 3], [3, 3], [4, 4], [4, 6], [3, 7], [0, 7]]],
  [[[4, 0], [2, 0], [0, 2], [0, 6], [1, 7], [3, 7], [4, 6], [4, 4], [3, 3], [0, 3]]],
  [[[0, 0], [4, 0], [1, 7]]],
  [
    [[1, 0], [3, 0], [4, 1], [4, 2.5], [3, 3.5], [1, 3.5], [0, 2.5], [0, 1], true],
    [[1, 3.5], [0, 4.5], [0, 6], [1, 7], [3, 7], [4, 6], [4, 4.5], [3, 3.5]],
  ],
  [[[4, 4], [1, 4], [0, 3], [0, 1], [1, 0], [3, 0], [4, 1], [4, 5], [2, 7], [0, 7]]],
];

export const isBrush = (tool) => BRUSHES.includes(tool);
export const appendable = ({ tool, opacity }) => opacity === 1 && APPENDABLE.includes(tool);

/** Whether the stroke leaves a mark. A tap with a shape doesn't, except for a number marker. */
export function draws({ tool, points }) {
  if (!points.length) return false;
  if (isBrush(tool) || tool === "number" || tool === "text") return true;
  const [[ax, ay], [bx, by]] = [points[0], points.at(-1)];
  return DIRECTIONAL.includes(tool) ? ax !== bx || ay !== by : ax !== bx && ay !== by;
}

function toPoints(samples, [width, height], start = 0) {
  const points = new Array(samples.length - start);
  for (let i = start; i < samples.length; i++) {
    const sample = samples[i];
    points[i - start] = [sample[0] * width, sample[1] * height, Math.min(Math.max(sample[2], 0), 1)];
  }
  return points;
}

/** Keep only the latest pressure at each position, in the fresh array from `toPoints`. */
function distinct(points) {
  let kept = 0;
  for (let i = 0; i < points.length; i++) {
    const point = points[i];
    const last = points[kept - 1];
    if (last && last[0] === point[0] && last[1] === point[1]) kept--;
    points[kept++] = point;
  }
  points.length = kept;
  return points;
}

const distance = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1]);
const between = (a, b, t) =>
  a.length === 2
    ? [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    : [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

const disc = (center, radius) => ({ center, radius });
const line = (points, closed = false) => ({ points, closed });

/** What one paint of one colour and alpha covers: the union of its areas, or of its lines. */
const layer = (color, alpha, { areas = [], lines = [], width = 0, flat = false, note = null }) =>
  ({ color, alpha, areas, lines, width, flat, note });

/** A line of varying width: a disc at every point and a quadrilateral between each two. */
function ribbon(points, radii, box = null) {
  const areas = [];
  for (let index = 0; index < points.length; index++) {
    const point = points[index];
    const x = point[0], y = point[1];
    const r = radii[index];
    if (r > 0 && (!box || (x + r + 1 >= box[0] && x - r - 1 <= box[2] && y + r + 1 >= box[1] && y - r - 1 <= box[3]))) {
      areas.push(disc([x, y], r));
    }
    if (!index) continue;
    const previous = points[index - 1];
    const u = previous[0], v = previous[1];
    const s = radii[index - 1];
    if (box) {
      const reach = Math.max(r, s) + 1;
      if (Math.max(x, u) + reach < box[0] || Math.min(x, u) - reach > box[2]
        || Math.max(y, v) + reach < box[1] || Math.min(y, v) - reach > box[3]) continue;
    }
    const length = distance(previous, point);
    const nx = (v - y) / length;
    const ny = (x - u) / length;
    // Wound like the discs, so that overlapping areas add up instead of cancelling.
    areas.push({ polygon: [[u - nx * s, v - ny * s], [x - nx * r, y - ny * r], [x + nx * r, y + ny * r], [u + nx * s, v + ny * s]] });
  }
  return areas;
}

function penRadii(points, width) {
  const radii = new Array(points.length);
  for (let i = 0; i < points.length; i++) radii[i] = (width * (0.3 + 1.4 * points[i][2])) / 2;
  return radii;
}

/** Adds points so that the taper of the brush has somewhere to show. */
function subdivide(points) {
  const result = points.slice(0, 1);
  for (let index = 1; index < points.length; index++) {
    const [from, to] = [points[index - 1], points[index]];
    // Two points alone would both be tips, without width.
    const steps = Math.max(points.length === 2 ? 2 : 1, Math.ceil(distance(from, to) / BRUSH_STEP));
    for (let step = 1; step <= steps; step++) result.push(between(from, to, step / steps));
  }
  return result;
}

function brushRadii(points, width) {
  const lengths = [0];
  for (let index = 1; index < points.length; index++) {
    lengths.push(lengths[index - 1] + distance(points[index - 1], points[index]));
  }
  const total = lengths.at(-1);
  const tip = Math.min(0.32 * total, 2 * width);
  return points.map(([, , pressure], index) => {
    const along = lengths[index];
    const taper = total ? Math.sin((Math.PI / 2) * Math.max(Math.min(1, along / tip, (total - along) / tip), 0)) : 1;
    return (width * (0.08 + 0.92 * pressure * pressure) * taper) / 2;
  });
}

function calligraphyRadii(points, width) {
  return points.map((point, index) => {
    const [a, b] = [points[index - 1] ?? point, points[index + 1] ?? point];
    const angle = Math.atan2(b[1] - a[1], b[0] - a[0]);
    const nib = distance(a, b) ? 0.2 + 0.8 * Math.abs(Math.sin(angle + Math.PI / 4)) : 1;
    return (width * nib) / 2;
  });
}

/** The dashes of a path, 2.5 widths long every 5 widths of its length. */
function dashes(points, width) {
  const lines = [];
  let start = 0;
  let dash = null;
  for (let index = 1; index < points.length; index++) {
    const [from, to] = [points[index - 1], points[index]];
    const length = distance(from, to);
    const end = start + length;
    const at = (along) => between(from, to, (along - start) / length);
    for (let j = Math.floor(start / (5 * width)); j * 5 * width < end; j++) {
      const [on, off] = [j * 5 * width, (5 * j + 2.5) * width];
      const [first, last] = [Math.max(start, on), Math.min(end, off)];
      if (last <= first) continue;
      // A dash that goes on from the previous segment continues its line.
      if (on < start && dash) dash.points.push(at(last));
      else lines.push((dash = line([at(first), at(last)])));
    }
    start = end;
  }
  return lines;
}

/** The points of a quadratic curve after `from`. */
function quadratic(from, control, to) {
  return Array.from({ length: QUADRATIC_STEPS }, (_, step) => {
    const s = (step + 1) / QUADRATIC_STEPS;
    return [0, 1].map((side) => (1 - s) ** 2 * from[side] + 2 * s * (1 - s) * control[side] + s * s * to[side]);
  });
}

/** The outline of a box with corners rounded by `z`. `tail` hangs from the bottom side. */
function roundedBox(left, top, right, bottom, z, tail = []) {
  const points = [
    [left + z, top],
    [right - z, top], ...quadratic([right - z, top], [right, top], [right, top + z]),
    [right, bottom - z], ...quadratic([right, bottom - z], [right, bottom], [right - z, bottom]),
    ...tail,
    [left + z, bottom], ...quadratic([left + z, bottom], [left, bottom], [left, bottom - z]),
    [left, top + z], ...quadratic([left, top + z], [left, top], [left + z, top]),
  ];
  // The last corner ends where the outline starts.
  points.pop();
  return points;
}

function arrowHead(tip, tail, width, limit) {
  const length = Math.min(5.5 * width, limit * distance(tail, tip));
  const angle = Math.atan2(tip[1] - tail[1], tip[0] - tail[0]);
  const arm = (side) => [
    tip[0] - length * Math.cos(angle + (side * Math.PI) / 6),
    tip[1] - length * Math.sin(angle + (side * Math.PI) / 6),
  ];
  return line([arm(-1), tip, arm(1)]);
}

/** The lines of the shape dragged from `a` to `b`. */
function outline(tool, a, b, width) {
  const [x, y] = a;
  const [u, v] = b;
  const [left, top] = [Math.min(x, u), Math.min(y, v)];
  const [w, h] = [Math.abs(u - x), Math.abs(v - y)];
  const m = Math.min(w, h);
  const normal = (coordinates) => coordinates.map(([s, t]) => [left + s * w, top + t * h]);
  switch (tool) {
    case "line":
      return [line([[x, y], [u, v]])];
    case "arrow":
      return [line([[x, y], [u, v]]), arrowHead([u, v], [x, y], width, 0.48)];
    case "doublearrow":
      return [line([[x, y], [u, v]]), arrowHead([u, v], [x, y], width, 0.4), arrowHead([x, y], [u, v], width, 0.4)];
    case "elbow": {
      if (!m) return outline("arrow", a, b, width);
      const z = Math.min(3 * width, m / 2);
      const before = [x, v - Math.sign(v - y) * z];
      const after = [x + Math.sign(u - x) * z, v];
      return [
        line([[x, y], before, ...quadratic(before, [x, v], after), [u, v]]),
        arrowHead([u, v], after, width, 0.48),
      ];
    }
    case "rectangle":
      return [line(normal([[0, 0], [1, 0], [1, 1], [0, 1]]), true)];
    case "rounded": {
      const z = Math.min(0.2 * m, 5 * width);
      return [line(roundedBox(left, top, left + w, top + h, z), true)];
    }
    case "ellipse": {
      const points = Array.from({ length: ELLIPSE_SIDES }, (_, side) => {
        const angle = (2 * Math.PI * side) / ELLIPSE_SIDES;
        return [0.5 + 0.5 * Math.cos(angle), 0.5 + 0.5 * Math.sin(angle)];
      });
      return [line(normal(points), true)];
    }
    case "triangle":
      return [line(normal([[0.5, 0], [1, 1], [0, 1]]), true)];
    case "diamond":
      return [line(normal([[0.5, 0], [1, 0.5], [0.5, 1], [0, 0.5]]), true)];
    case "star": {
      const points = Array.from({ length: 10 }, (_, index) => {
        const angle = (index * Math.PI) / 5;
        const r = index % 2 ? 0.44 : 1;
        return [
          0.5 + (0.5 * r * Math.sin(angle)) / Math.sin((2 * Math.PI) / 5),
          (1 - r * Math.cos(angle)) / (1 + Math.cos(Math.PI / 5)),
        ];
      });
      return [line(normal(points), true)];
    }
    case "bracket":
      return [
        line(normal([[0.22, 0], [0, 0], [0, 1], [0.22, 1]])),
        line(normal([[0.78, 0], [1, 0], [1, 1], [0.78, 1]])),
      ];
    case "bubble": {
      const base = top + 0.76 * h;
      const tail = normal([[0.48, 0.76], [0.22, 1], [0.28, 0.76]]);
      const z = Math.min(0.2 * m, 5 * width);
      return [line(roundedBox(left, top, left + w, base, z, tail), true)];
    }
    case "check":
      return [line(normal([[0, 0.51], [0.36, 1], [1, 0]]))];
    case "cross":
      return [line(normal([[0, 0], [1, 1]])), line(normal([[1, 0], [0, 1]]))];
    default:
      return [];
  }
}

/** White or nearly black, whichever stands out from `color`. */
function contrast(color) {
  const [red, green, blue] = [16, 8, 0].map((shift) => (color >> shift) & 0xff);
  return 0.299 * red + 0.587 * green + 0.114 * blue > 155 ? 0x121416 : 0xffffff;
}

/** A disc with a number in it. */
function marker([u, v], number, color, width) {
  const digits = [...String(number)];
  const s = Math.min(Math.max(0.75 * width, 2.5), 5);
  const w = 6 * digits.length - 2;
  const radius = Math.max(6 * s, (w / 2 + 2) * s);
  const ink = contrast(color);
  const lines = digits.flatMap((digit, index) =>
    DIGITS[digit].map((path) => {
      const closed = path.at(-1) === true;
      const points = (closed ? path.slice(0, -1) : path).map(([x, y]) => [
        u - (w * s) / 2 + (6 * index + x) * s,
        v + (y - 3.5) * s,
      ]);
      return line(points, closed);
    }),
  );
  return [layer(color, 1, { areas: [disc([u, v], radius)] }), layer(ink, 1, { lines, width: 1.14 * s })];
}

/** Where the width of a written line is measured. */
let ruler = null;
/** What measures text of a size, as `write` draws it. */
function rule(size, bold) {
  ruler ??= new OffscreenCanvas(1, 1).getContext("2d");
  ruler.font = textFont(size, bold);
  ruler.textRendering = "geometricPrecision";
  return ruler;
}

const graphemes = new Intl.Segmenter();

/** A typed line cut into lines that `fits`, between words where it can be. */
function wrap(typed, fits) {
  const lines = [];
  let line = "";
  // Each word with the spaces before it, which go when the line breaks at them.
  for (const [piece, word] of typed.matchAll(/ *([^ ]+)/g)) {
    if (fits(line + piece)) {
      line += piece;
      continue;
    }
    if (line) lines.push(line);
    line = "";
    // A word alone on its line breaks inside it if it has to.
    for (const { segment } of graphemes.segment(word)) {
      if (line && !fits(line + segment)) {
        lines.push(line);
        line = "";
      }
      line += segment;
    }
  }
  return [...lines, line];
}

/**
 * A text as it is placed by a tap at `[x, y]`, both 0..1 of the shared screen: broken into lines so
 * that all of it is on the screen, with `at` moved only as far as that takes. `null` if it can't be.
 * Only the page that places a text does this: the breaks it adds are part of the text from then on.
 */
export function layOut(text, size, [x, y], [width, height], bold) {
  const typed = text.split("\n");
  if (typed.length > TEXT_LINES) return null;
  const context = rule(size, bold);
  const measure = (part) => {
    const { width, actualBoundingBoxRight } = context.measureText(part);
    return Math.max(width, actualBoundingBoxRight) * NOTE_SLACK;
  };
  const room = width - 2 * NOTE_MARGIN;
  const line = size * TEXT_LINE;
  const comfortable = Math.min(NOTE_WIDEST * size, room);
  const after = Math.min(width - NOTE_MARGIN - x * width, comfortable);
  // Lines get longer only as far as it takes for the note to fit, past what is comfortable only if it
  // fits no other way, as on a wide and low screen.
  for (let most = Math.max(after, Math.min(NOTE_NARROWEST * size, comfortable)); ; most = Math.min(most * 1.1, room)) {
    const lines = typed.flatMap((words) => wrap(words, (part) => measure(part) <= most));
    const [used, tall] = [Math.max(...lines.map(measure)), lines.length * line];
    if (lines.length <= TEXT_LINES && used <= room && tall <= height - 2 * NOTE_MARGIN) {
      const left = Math.max(Math.min(x * width, width - NOTE_MARGIN - used), NOTE_MARGIN);
      const top = Math.max(Math.min(y * height - line / 2, height - NOTE_MARGIN - tall), NOTE_MARGIN);
      // In the precision the computer keeps, as samples are.
      return { text: lines.join("\n"), at: [left / width, (top + line / 2) / height].map(Math.fround) };
    }
    if (most >= room) return null;
  }
}

/**
 * A written text: its lines as it holds them, the first one starting at `[x, y]`, halfway up. Its areas are
 * the boxes of the lines, which hold all their ink, also that of characters from other fonts.
 */
function written([x, y], { text, color, width: size, bold, background }) {
  const context = rule(size, bold);
  const [line, edge] = [size * TEXT_LINE, size * TEXT_EDGE];
  const lines = text.split("\n").map((words, index) => ({ words, baseline: y + index * line + size * TEXT_BASELINE }));
  const areas = lines.filter(({ words }) => words).map(({ words, baseline }) => {
    const ink = context.measureText(words);
    const middle = baseline - size * TEXT_BASELINE;
    const pad = background ? 2 * edge : edge;
    const left = x - Math.max(ink.actualBoundingBoxLeft, 0) - pad;
    const right = x + Math.max(ink.actualBoundingBoxRight, ink.width) + pad;
    const top = Math.min(middle - line / 2, baseline - ink.actualBoundingBoxAscent - edge);
    const bottom = Math.max(middle + line / 2, baseline + ink.actualBoundingBoxDescent + edge);
    return { polygon: [[left, top], [right, top], [right, bottom], [left, bottom]] };
  });
  return layer(color, 1, { areas, note: { x, y, size, lines, edge, bold, background } });
}

/** Writes the lines of a text over their contrasting edge. */
function write(context, color, { x, y, size, lines, edge, bold, background, at, angle }) {
  if (at) {
    context.translate(...at);
    context.rotate(angle);
    context.translate(-x, -y);
  }
  context.font = textFont(size, bold);
  context.textAlign = "left";
  context.textBaseline = "alphabetic";
  context.textRendering = "geometricPrecision";
  // Centred on the contour of each letter, so half of it shows.
  context.lineWidth = 2 * edge;
  context.lineJoin = "round";
  context.strokeStyle = `#${contrast(color).toString(16).padStart(6, "0")}`;
  for (const { words, baseline } of lines) {
    // As the computer does, a line that starts in a right-to-left script is ordered that way.
    context.direction = /^[^\p{L}]*[\p{Script=Arabic}\p{Script=Hebrew}]/u.test(words) ? "rtl" : "ltr";
    if (!words) continue;
    if (background) {
      const top = baseline - size * (TEXT_BASELINE + TEXT_LINE / 2);
      context.save();
      context.fillStyle = context.strokeStyle;
      context.beginPath();
      context.roundRect(x - 2 * edge, top, context.measureText(words).width + 4 * edge, size * TEXT_LINE, edge);
      context.fill();
      context.restore();
    } else context.strokeText(words, x, baseline);
    context.fillText(words, x, baseline);
  }
}

/** What a stroke paints, from bottom to top, in points of a `screen` of that size. */
export function layers(stroke, screen, box = null, start = 0) {
  if (!draws(stroke)) return [];
  // Build first, then turn the outlines. An upright clip cannot cull the original samples.
  const list = geometry(stroke, screen, stroke.transform ? null : box, start);
  if (!stroke.transform) return list;
  const { offset, angle, scale } = stroke.transform;
  const x = stroke.points[0][0] * screen[0], y = stroke.points[0][1] * screen[1];
  const at = [x + offset[0] * screen[0], y + offset[1] * screen[1]];
  const sin = Math.sin(angle), cos = Math.cos(angle);
  const move = ([px, py]) => [
    at[0] + scale * ((px - x) * cos - (py - y) * sin),
    at[1] + scale * ((px - x) * sin + (py - y) * cos),
  ];
  for (const layer of list) {
    layer.width *= scale;
    for (const line of layer.lines) line.points = line.points.map(move);
    for (const area of layer.areas) {
      if (area.polygon) area.polygon = area.polygon.map(move);
      else {
        area.center = move(area.center);
        area.radius *= scale;
      }
    }
    if (layer.note) Object.assign(layer.note, { at, angle });
  }
  return list;
}

function geometry(stroke, screen, box, start) {
  const { tool, color, width, opacity, fill } = stroke;
  const points = distinct(toPoints(stroke.points, screen, start));
  const first = points[0], last = points.at(-1);
  const single = points.length === 1;
  /** A line of constant width, or a dot for a single point. */
  const constant = (ink, alpha, size) =>
    layer(ink, alpha, single ? { areas: [disc(first, size / 2)] } : { lines: [line(points)], width: size });

  switch (tool) {
    case "pen":
      return [layer(color, opacity, { areas: ribbon(points, penRadii(points, width), box) })];
    case "fineliner":
    case "marker":
      return [constant(color, opacity, width)];
    case "highlighter": {
      if (!single) return [layer(color, opacity, { lines: [line(points)], width, flat: true })];
      const [x, y] = first;
      const half = width / 2;
      const square = [[x - half, y - half], [x + half, y - half], [x + half, y + half], [x - half, y + half]];
      return [layer(color, opacity, { areas: [{ polygon: square }] })];
    }
    case "brush": {
      const fine = subdivide(points);
      return [layer(color, opacity, { areas: ribbon(fine, brushRadii(fine, width), box) })];
    }
    case "calligraphy":
      return [layer(color, opacity, { areas: ribbon(points, calligraphyRadii(points, width), box) })];
    case "dashed":
      return single ? [constant(color, opacity, width)] : [layer(color, opacity, { lines: dashes(points, width), width })];
    case "neon": {
      const core = [16, 8, 0].reduce(
        (result, shift) => result | (Math.floor(0.45 * ((color >> shift) & 0xff) + 0.55 * 255 + 0.5) << shift),
        0,
      );
      return [
        constant(color, 0.16 * opacity, NEON_WIDTHS[0] * width),
        constant(color, 0.7 * opacity, NEON_WIDTHS[1] * width),
        constant(core, opacity, NEON_WIDTHS[2] * width),
      ];
    }
    case "number":
      return marker(last, stroke.number ?? 1, color, width);
    case "text":
      return [written(first, stroke)];
    default: {
      const lines = outline(tool, first, last, width);
      const stroked = layer(color, 1, { lines, width });
      if (!CLOSED.includes(tool) || fill === "outline") return [stroked];
      const inside = layer(color, fill === "tint" ? TINT_ALPHA : 1, { areas: [{ polygon: lines[0].points }] });
      return [inside, stroked];
    }
  }
}

function addPolygon(context, points, closed) {
  context.moveTo(points[0][0], points[0][1]);
  for (let index = 1; index < points.length; index++) context.lineTo(points[index][0], points[index][1]);
  if (closed) context.closePath();
}

/** The box around points or normalized samples, `reach` wider on every side, in screen points. */
function boxAround(points, reach, width = 1, height = 1, start = 0) {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (let i = start; i < points.length; i++) {
    const x = points[i][0] * width;
    const y = points[i][1] * height;
    left = Math.min(left, x);
    top = Math.min(top, y);
    right = Math.max(right, x);
    bottom = Math.max(bottom, y);
  }
  return [left - reach, top - reach, right + reach, bottom + reach];
}

/** Whether two boxes come closer than `gap`. */
const meet = ([a, b, c, d], [left, top, right, bottom], gap = 0) =>
  a - gap <= right && left <= c + gap && b - gap <= bottom && top <= d + gap;

/**
 * The most areas filled as one path. Chrome takes most of a second to fill the thousands of
 * overlapping areas of a long brush stroke at once, and a few milliseconds in small groups.
 */
const AREAS_PER_FILL = 16;

/** Whether an area may show in `box`, with a point to spare for edge pixels. */
function areaShows({ center, radius = 0, polygon }, box) {
  if (!polygon) {
    const r = radius + 1;
    return center[0] + r >= box[0] && center[0] - r <= box[2] && center[1] + r >= box[1] && center[1] - r <= box[3];
  }
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
  for (let i = 0; i < polygon.length; i++) {
    const x = polygon[i][0], y = polygon[i][1];
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  return maxX + 1 >= box[0] && minX - 1 <= box[2] && maxY + 1 >= box[1] && minY - 1 <= box[3];
}

/** Fills areas, or only the groups of them that may show in `box`. */
function fill(context, areas, box) {
  for (let from = 0; from < areas.length; from += AREAS_PER_FILL) {
    const end = Math.min(from + AREAS_PER_FILL, areas.length);
    if (box) {
      let visible = false;
      for (let i = from; i < end; i++) {
        if (areaShows(areas[i], box)) {
          visible = true;
          break;
        }
      }
      if (!visible) continue;
    }
    context.beginPath();
    for (let i = from; i < end; i++) {
      const { center, radius, polygon } = areas[i];
      if (polygon) {
        addPolygon(context, polygon, true);
      } else {
        context.moveTo(center[0] + radius, center[1]);
        context.arc(center[0], center[1], radius, 0, 2 * Math.PI);
      }
    }
    context.fill();
  }
}

/** Where a see-through layer of many areas is filled opaque, to be faded as one. */
let scratch = null;

function fillFaded(context, areas, alpha, box) {
  const { width, height } = context.canvas;
  if (scratch?.canvas.width !== width || scratch.canvas.height !== height) {
    scratch = new OffscreenCanvas(width, height).getContext("2d");
  }
  const transform = context.getTransform();
  // Only the pixels around the areas are cleared and copied.
  let [left, top, right, bottom] = [width, height, 0, 0];
  for (const { center, radius, polygon } of box ? [{ polygon: [box.slice(0, 2), box.slice(2)] }] : areas) {
    const corners = polygon ?? [
      [center[0] - radius, center[1] - radius],
      [center[0] + radius, center[1] + radius],
    ];
    for (const [x, y] of corners) {
      left = Math.min(left, transform.a * x + transform.e);
      right = Math.max(right, transform.a * x + transform.e);
      top = Math.min(top, transform.d * y + transform.f);
      bottom = Math.max(bottom, transform.d * y + transform.f);
    }
  }
  [left, top] = [Math.max(Math.floor(left) - 1, 0), Math.max(Math.floor(top) - 1, 0)];
  [right, bottom] = [Math.min(Math.ceil(right) + 1, width), Math.min(Math.ceil(bottom) + 1, height)];
  if (right <= left || bottom <= top) return;

  scratch.setTransform(1, 0, 0, 1, 0, 0);
  scratch.clearRect(left, top, right - left, bottom - top);
  scratch.setTransform(transform);
  scratch.fillStyle = context.fillStyle;
  fill(scratch, areas, box);

  context.save();
  context.setTransform(1, 0, 0, 1, 0, 0);
  context.globalAlpha = alpha;
  context.drawImage(scratch.canvas, left, top, right - left, bottom - top, left, top, right - left, bottom - top);
  context.restore();
}

/** Like brush_reach in src/paint.rs, including one point for antialiasing. */
function brushReach(tool, width) {
  const radius = tool === "neon" ? NEON_WIDTHS[0] / 2 : tool === "pen" ? 0.85 : 0.5;
  return radius * width + 1;
}

/**
 * The box, in points, that can look different since a brush stroke had only `count` samples: its
 * new samples and the end it had.
 */
export function changed({ tool, width, points }, count, screen) {
  const [sw, sh] = screen;
  let from = Math.max(count - 1, 0);
  // A resting pen repeats its position, and a new pressure there redraws the segment that led to it.
  if (count > 0) {
    const [rx, ry] = points[count - 1];
    while (from > 0 && points[from][0] === rx && points[from][1] === ry) from--;
  }
  if (tool === "brush") {
    // Its end was a tip: up to 0.32 of a short stroke, which changes all of it, or 2 widths.
    let length = 0;
    for (let index = 1; index < count && length < 6.25 * width; index++) {
      length += Math.hypot((points[index][0] - points[index - 1][0]) * sw, (points[index][1] - points[index - 1][1]) * sh);
    }
    if (length < 6.25 * width) from = 0;
    for (let tip = 0; from > 0 && tip < 2 * width; from--) {
      tip += Math.hypot((points[from][0] - points[from - 1][0]) * sw, (points[from][1] - points[from - 1][1]) * sh);
    }
  }
  // The angle of a nib takes the samples around it.
  return boxAround(points, brushReach(tool, width), sw, sh, Math.max(from - 2, 0));
}

/**
 * Paints a stroke, or only what the samples from `start` on add to an `appendable` one. `target` is
 * where the whole screen falls on the context, in pixels, and `screen` its size in points. Without
 * `screen`, a point is a pixel. With `box`, in points, what doesn't show in it may be left out.
 */
export function paint(context, stroke, target, start = 0, box = null) {
  const screen = target.screen ?? [target.width, target.height];
  const list = start
    ? layers(stroke, screen, null, start - 1)
    : box && !erasable.has(stroke)
      ? layers(stroke, screen, box)
      : cachedLayers(stroke, screen);
  context.save();
  context.translate(target.left, target.top);
  context.scale(target.width / screen[0], target.height / screen[1]);
  for (const { color, alpha, areas, lines, width, flat, note } of list) {
    context.globalAlpha = alpha;
    context.fillStyle = context.strokeStyle = `#${color.toString(16).padStart(6, "0")}`;
    if (note) {
      write(context, color, note);
      continue;
    }
    // Where a layer overlaps itself the alpha applies once: its areas, and its lines, are each one
    // path, or opaque on a canvas of their own.
    if (alpha < 1 && areas.length > AREAS_PER_FILL) fillFaded(context, areas, alpha, box);
    else fill(context, areas, box);
    if (lines.length) {
      context.lineWidth = width;
      context.lineCap = flat ? "butt" : "round";
      context.lineJoin = flat ? "bevel" : "round";
      context.beginPath();
      for (const { points: path, closed } of lines) addPolygon(context, path, closed);
      context.stroke();
    }
  }
  context.restore();
}

// ---- Eraser ----------------------------------------------------------------

/** The distance from `p` to the segment `a`–`b`. */
function toSegment(p, a, b) {
  const dx = b[0] - a[0], dy = b[1] - a[1];
  const t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy || 1);
  const along = Math.min(Math.max(t, 0), 1);
  return Math.hypot(a[0] + dx * along - p[0], a[1] + dy * along - p[1]);
}

const side = (a, b, p) => (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);

/** The distance between the segments `a`–`b` and `c`–`d`. */
function apart(a, b, c, d) {
  if (side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0) return 0;
  return Math.min(toSegment(a, c, d), toSegment(b, c, d), toSegment(c, a, b), toSegment(d, a, b));
}

function inside(point, polygon) {
  let crossings = 0;
  polygon.forEach((b, index) => {
    const a = polygon.at(index - 1);
    if (a[1] > point[1] !== b[1] > point[1] && point[0] < a[0] + ((point[1] - a[1]) / (b[1] - a[1])) * (b[0] - a[0])) {
      crossings++;
    }
  });
  return crossings % 2 === 1;
}

/** The highlighter's rectangle and bevel as drawn by `flat_line` in src/paint.rs. */
function flatCorners([x, y], [u, v], radius) {
  const scale = radius / (Math.hypot(u - x, v - y) || 1);
  const nx = (y - v) * scale, ny = (u - x) * scale;
  return [[x + nx, y + ny], [u + nx, v + ny], [u - nx, v - ny], [x - nx, y - ny]];
}

function hitsFlatSegment(points, index, radius, touches) {
  const start = points[index - 1], end = points[index];
  const corners = flatCorners(start, end, radius);
  if (touches(corners)) return true;
  if (index === 1 || side(points[index - 2], start, end) === 0) return false;
  const before = flatCorners(points[index - 2], start, radius);
  return touches([start, before[1], corners[0]]) || touches([start, before[2], corners[3]]);
}

/** The layers of strokes and the boxes around them, reused across redraws, exports and erasing. */
let erasable = new WeakMap();
let boxes = new WeakMap();
let cachedScreen = null;

/** Forgets them, when the screen changes size or a font arrives. */
export function forget() {
  erasable = new WeakMap();
  boxes = new WeakMap();
  cachedScreen = null;
}

function ensureScreen(screen) {
  if (!cachedScreen || cachedScreen[0] !== screen[0] || cachedScreen[1] !== screen[1]) {
    erasable = new WeakMap();
    boxes = new WeakMap();
    cachedScreen = [screen[0], screen[1]];
  }
}

function cachedLayers(stroke, screen) {
  ensureScreen(screen);
  const entry = erasable.get(stroke);
  if (entry && entry.points === stroke.points && entry.length === stroke.points.length && entry.number === stroke.number) {
    return entry.layers;
  }
  const built = layers(stroke, screen);
  erasable.set(stroke, { points: stroke.points, length: stroke.points.length, number: stroke.number, layers: built });
  return built;
}

/** Tight bounds along the selection axes, including the paint outside the sampled path. */
export function inkBox(stroke, screen, angle = 0) {
  const sin = Math.sin(angle), cos = Math.cos(angle);
  let l = Infinity, t = Infinity, r = -Infinity, b = -Infinity;
  function include([x, y], d) {
    const u = x * cos + y * sin, v = y * cos - x * sin;
    l = Math.min(l, u - d);
    t = Math.min(t, v - d);
    r = Math.max(r, u + d);
    b = Math.max(b, v + d);
  }
  for (const { areas, lines, width, flat } of cachedLayers(stroke, screen)) {
    for (const { center, radius, polygon } of areas) {
      if (polygon) for (const point of polygon) include(point, 0);
      else include(center, radius);
    }
    for (const { points } of lines) {
      if (!flat) {
        for (const point of points) include(point, width / 2);
      } else {
        for (let i = 1; i < points.length; i++) {
          for (const corner of flatCorners(points[i - 1], points[i], width / 2)) include(corner, 0);
        }
      }
    }
  }
  return [l, t, r, b];
}

/** A box, in points, that holds all the ink of a stroke. */
export function bounds(stroke, screen) {
  ensureScreen(screen);
  const entry = boxes.get(stroke);
  if (entry && entry.points === stroke.points && entry.length === stroke.points.length) return entry.box;
  let box;
  if (stroke.tool === "text" || stroke.transform) {
    box = inkBox(stroke, screen);
    box = [box[0] - 1, box[1] - 1, box[2] + 1, box[3] + 1];
  } else {
    // Arrowheads reach the furthest from the samples, 3.25 widths. Markers have a size of their own.
    const reach = isBrush(stroke.tool) ? brushReach(stroke.tool, stroke.width)
      : stroke.tool === "number" ? 100 : 3.5 * stroke.width + 1;
    box = boxAround(stroke.points, reach, screen[0], screen[1]);
  }
  boxes.set(stroke, { points: stroke.points, length: stroke.points.length, box });
  return box;
}

/** Whether a finished stroke may have ink in a box. */
export const reaches = (stroke, box, screen) => meet(bounds(stroke, screen), box);

/** Whether the pen sweeping from the sample `from` to the sample `to` touches the ink of a stroke. */
export function hits(stroke, from, to, screen, reach = ERASER_REACH) {
  const ax = from[0] * screen[0], ay = from[1] * screen[1];
  const bx = to[0] * screen[0], by = to[1] * screen[1];
  const box = bounds(stroke, screen);
  if (Math.min(ax, bx) - reach > box[2] || Math.max(ax, bx) + reach < box[0]
    || Math.min(ay, by) - reach > box[3] || Math.max(ay, by) + reach < box[1]) return false;
  const a = [ax, ay], b = [bx, by];
  const near = (path, closed, reach) =>
    path.some((point, index) => (index || closed) && apart(a, b, path.at(index - 1), point) <= reach);
  const touches = (polygon) => inside(a, polygon) || near(polygon, true, reach);
  return cachedLayers(stroke, screen).some(({ areas, lines, width, flat }) => {
    if (areas.some(({ center, radius, polygon }) =>
      polygon ? touches(polygon) : toSegment(center, a, b) <= radius + reach,
    )) return true;
    const radius = width / 2;
    return lines.some(({ points, closed }) => {
      if (!flat) return near(points, closed, radius + reach);
      // Distance alone gives each segment round ends. Only build the corners of nearby segments.
      return points.some((point, i) => i > 0 && apart(a, b, points[i - 1], point) <= radius + reach
        && hitsFlatSegment(points, i, radius, touches));
    });
  });
}
