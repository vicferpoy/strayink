// Tablet-only selection geometry. The handles are painted on the displayed frame, never the ink
// layer. Work in computer points, except for the handles and their hit targets, in CSS pixels.
import { hits, inkBox } from "./ink.js";

const IDENTITY = { offset: [0, 0], angle: 0, scale: 1 };
const turn = ([x, y], angle) => [
  x * Math.cos(angle) - y * Math.sin(angle), x * Math.sin(angle) + y * Math.cos(angle),
];
const length = ([x, y]) => Math.hypot(x, y);
const minus = ([x, y], [u, v]) => [x - u, y - v];
const plus = ([x, y], [u, v]) => [x + u, y + v];
const times = ([x, y], scale) => [x * scale, y * scale];
const point = ([x, y], screen) => [x * screen[0], y * screen[1]];
const limit = (value, low, high) => Math.min(high, Math.max(low, value));
const center = ([l, t, r, b]) => [(l + r) / 2, (t + b) / 2];

export const grouped = (items) =>
  items.length > 1 && Boolean(items[0].group) && items.every((s) => s.group === items[0].group);

/** Selecting any part of a group takes the whole group, in drawing order. */
function expand(strokes, picked) {
  const groups = new Set(picked.map((s) => s.group).filter(Boolean));
  const members = new Set(picked);
  return strokes.filter((s) => members.has(s) || groups.has(s.group));
}

function extent(items, screen, angle) {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const stroke of items) {
    const [l, t, r, b] = inkBox(stroke, screen, angle);
    left = Math.min(left, l);
    top = Math.min(top, t);
    right = Math.max(right, r);
    bottom = Math.max(bottom, b);
  }
  return [left, top, right, bottom];
}

/** The first member supplies a stable orientation while turning a group. */
export function frame(items, screen, unit) {
  const angle = items[0].transform?.angle ?? 0;
  const box = extent(items, screen, angle);
  const mid = turn(center(box), angle);
  const x = Math.max((box[2] - box[0]) / (2 * unit) + 7, 23);
  const y = Math.max((box[3] - box[1]) / (2 * unit) + 6, 23);
  const corners = [[-x, -y], [x, -y], [x, y], [-x, y]];
  const handles = [[0, -y - 32], [0, y + 32], [x + 32, 0], [-x - 32, 0]];
  const rotate = handles.find((p) => {
    const pos = plus(mid, turn(times(p, unit), angle));
    return pos.every((v, i) => v >= 14 * unit && v <= screen[i] - 14 * unit);
  }) ?? [0, -y + 22];
  return { mid, angle, x, y, corners, rotate, dashed: items.length > 1 && !grouped(items) };
}

export function outline(context, area, screen, selection, marquee) {
  context.save();
  context.translate(area.left, area.top);
  context.scale(devicePixelRatio, devicePixelRatio);
  const unit = devicePixelRatio * screen[0] / area.width;
  context.beginPath();
  if (marquee) {
    const { start, end } = marquee;
    context.rect(...times(start, 1 / unit), ...times(minus(end, start), 1 / unit));
    context.fillStyle = "#17181a12";
    context.fill();
  } else {
    const { mid, angle, x, y, rotate } = selection;
    context.translate(...times(mid, 1 / unit));
    context.rotate(angle);
    context.rect(-x, -y, 2 * x, 2 * y);
    context.moveTo(limit(rotate[0], -x, x), limit(rotate[1], -y, y));
    context.lineTo(...rotate);
  }
  if (marquee || selection.dashed) context.setLineDash([7, 4]);
  context.strokeStyle = "#fff";
  context.lineWidth = 3.5;
  context.stroke();
  context.strokeStyle = "#17181a";
  context.lineWidth = 1.6;
  context.stroke();
  if (!marquee) {
    context.setLineDash([]);
    context.fillStyle = "#fff";
    for (const [x, y] of selection.corners) {
      context.beginPath();
      context.roundRect(x - 5, y - 5, 10, 10, 2);
      context.fill();
      context.stroke();
    }
    context.translate(...selection.rotate);
    context.beginPath();
    context.arc(0, 0, 13, 0, Math.PI * 2);
    context.fillStyle = "#222427";
    context.fill();
    context.strokeStyle = "#fff";
    context.stroke();
    context.beginPath();
    context.arc(0, 0, 5.5, 0.4, Math.PI * 2 - 0.4);
    context.moveTo(5, -7);
    context.lineTo(5, -2);
    context.lineTo(0, -2);
    context.stroke();
  }
  context.restore();
}

/** The text tool only picks existing notes. A miss there keeps the usual tap to write. */
export function pick(strokes, items, screen, unit, sample, textOnly) {
  const start = point(sample, screen);
  const hit = strokes.findLast((s) => (!textOnly || s.tool === "text") && hits(s, sample, sample, screen, 6 * unit));
  if (items.length) {
    const box = frame(items, screen, unit);
    const local = times(turn(minus(start, box.mid), -box.angle), 1 / unit);
    const near = (handle) => length(minus(local, handle)) <= 21;
    if (near(box.rotate)) return { items, start, box, action: "rotate" };
    if (box.corners.some(near)) return { items, start, box, action: "scale" };
    if (Math.abs(local[0]) <= box.x && Math.abs(local[1]) <= box.y) {
      return { items, start, box, action: "move", hit: items.includes(hit) ? hit : null };
    }
  }
  if (hit) {
    const picked = expand(strokes, [hit]);
    return { items: picked, start, box: frame(picked, screen, unit), action: "move", hit };
  }
  if (!textOnly) return { items: [], start, action: "marquee" };
  return null;
}

/** A stroke belongs to the marquee when the center of its ink lies inside. */
export function enclosed(strokes, { start, end }, screen) {
  return expand(strokes, strokes.filter((stroke) => center(inkBox(stroke, screen)).every((v, i) =>
    v >= Math.min(start[i], end[i]) && v <= Math.max(start[i], end[i]))));
}

/** The same shape as Edit::Note. Text uses a real font size, even after scaling the whole group. */
export function noteEdit(stroke) {
  const { text, width, bold = false, background = false, transform = IDENTITY } = stroke;
  return { text, width, bold, background, transform };
}

/** Exchange just the requested properties. The inverse never copies samples. */
export function exchange(stroke, edit) {
  if (edit.note) return [{ ...stroke, ...edit.note }, { note: noteEdit(stroke) }];
  if (edit.transform) return [{ ...stroke, transform: edit.transform }, { transform: stroke.transform ?? IDENTITY }];
  if ("group" in edit) return [{ ...stroke, group: edit.group }, { group: stroke.group ?? 0 }];
  return [{ ...stroke, color: edit.color }, { color: stroke.color }];
}

/** Don't lose the annotation at an edge. Leave large drawings intact if a resize already clipped them. */
export function fitEdits(items, edits, screen, unit) {
  const next = edits.map((edit, i) => exchange(items[i], edit)[0]);
  const box = extent(next, screen, 0);
  if (screen.some((side, i) => box[i + 2] - box[i] > side)) {
    // Don't strand the handles outside the picture. A window that shrank can already clip a mark.
    const before = extent(items, screen, 0);
    if (screen.some((side, i) => box[i + 2] - box[i] > Math.max(side, before[i + 2] - before[i]) + 0.01)) return null;
  }
  const shift = screen.map((side, i) => {
    const margin = limit((side - (box[i + 2] - box[i])) / 2, 0, 14 * unit);
    const low = margin - box[i], high = side - margin - box[i + 2];
    return limit(0, Math.min(low, high), Math.max(low, high)) / side;
  });
  for (const edit of edits) {
    const transform = (edit.note ?? edit).transform;
    transform.offset = plus(transform.offset, shift).map(Math.fround);
    if (transform.offset.some((v) => Math.abs(v) > 2)) return null;
  }
  return edits.map((edit, i) => [items[i].id, edit]);
}

/** Always transform the originals. Intermediate samples are only a preview, not history. */
export function dragSelection(gesture, sample, screen, unit) {
  const { action, start, items, box } = gesture;
  const end = point(sample, screen);
  if (action === "marquee") {
    gesture.end = end;
    return [];
  }
  const from = minus(start, box.mid), to = minus(end, box.mid);
  let angle = 0, scale = 1;
  if (action === "rotate") {
    angle = Math.atan2(to[1], to[0]) - Math.atan2(from[1], from[0]);
    const straight = Math.round((box.angle + angle) / (Math.PI / 4)) * (Math.PI / 4);
    if (Math.abs(straight - box.angle - angle) < 0.04) angle = straight - box.angle;
  }
  if (action === "scale") {
    scale = length(to) / (length(from) || 1);
    for (const stroke of items) {
      const current = stroke.transform?.scale ?? 1;
      scale = stroke.tool === "text" ? limit(scale, 12 / stroke.width, 96 / stroke.width)
        : limit(scale, 0.05 / current, 16 / current);
    }
  }
  const edits = items.map((stroke) => {
    const old = stroke.transform ?? IDENTITY;
    const origin = point(stroke.points[0], screen);
    const anchor = plus(origin, point(old.offset, screen));
    const moved = action === "move" ? plus(anchor, minus(end, start))
      : plus(box.mid, times(turn(minus(anchor, box.mid), angle), scale));
    const transform = {
      offset: minus(moved, origin).map((v, i) => v / screen[i]),
      angle: Math.fround((old.angle + angle) % (2 * Math.PI)),
      scale: Math.fround(old.scale * (stroke.tool === "text" ? 1 : scale)),
    };
    if (stroke.tool !== "text" || scale === 1) return { transform };
    return { note: { ...noteEdit(stroke), width: Math.fround(stroke.width * scale), transform } };
  });
  return fitEdits(items, edits, screen, unit);
}
