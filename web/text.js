// The panel where a text is written before it is placed: the field, its size and two buttons. The field
// is a plain one, so the device's keyboard, dictation and pen handwriting work in it on their own.

const SIZE = "strayink.text-size";
const DEFAULT_SIZE = 28;
const CHARACTERS = 500;
/** The computer counts every line, including blank lines and those added by `layOut`. */
export const TEXT_LINES = 500;

const byId = (id) => document.getElementById(id);

/** What the field holds as the computer accepts it, or nothing: see `is_text` in src/ink.rs. */
function clean(value) {
  const lines = value
    .toWellFormed()
    .replace(/\r\n?|[\u2028\u2029]/g, "\n")
    .replaceAll("\t", " ")
    .replace(/[^\P{Cc}\n]/gu, "")
    .split("\n")
    .map((line) => line.trimEnd());
  // The first line is the one that goes where the pen taps.
  while (lines.length && !lines[0]) lines.shift();
  while (lines.length && !lines.at(-1)) lines.pop();
  const text = lines.join("\n");
  // A zero-width space, say, would be placed and never seen.
  return /[^\s\p{Cf}\p{Default_Ignorable_Code_Point}]/u.test(text) ? text : "";
}

/** The character limit excludes line breaks. `layOut` checks the line limit as it wraps. */
export const tooLong = (text) => [...text.replaceAll("\n", "")].length > CHARACTERS;

/** Builds the panel. What closing it does with its text is up to whoever opens it. */
export function createText() {
  const panel = byId("text-panel");
  const field = byId("note");
  const size = byId("text-size");
  const button = byId("note-place");

  // An edit borrows the same field and keyboard, but never becomes a note waiting to be placed.
  let editing = null;

  const render = () => {
    size.style.setProperty("--filled", `${((size.value - size.min) / (size.max - size.min)) * 100}%`);
    size.ariaValueText = size.nextElementSibling.textContent = `${size.value} pt`;
    button.disabled = !clean(field.value);
  };

  /**
   * Keeps the panel in the upper half of the window, where a keyboard doesn't reach, and above one
   * that reaches further. So the browser has no reason to move the page to show the field.
   */
  const lift = () => {
    if (!panel.matches(":popover-open")) return;
    const { offsetTop, height } = visualViewport;
    // Never taller than what is in sight, so that large text leaves its buttons to be scrolled to.
    panel.style.maxHeight = `${height - 16}px`;
    const bottom = Math.min(offsetTop + height, innerHeight / 2) - 8;
    const below = byId("dock").getBoundingClientRect().bottom + 9;
    panel.style.setProperty("--top", `${Math.max(Math.min(below, bottom - panel.offsetHeight), offsetTop + 8)}px`);
  };

  const clear = () => {
    field.value = "";
    render();
  };

  try {
    // A range keeps what is outside of it at its ends.
    size.value = Number(localStorage.getItem(SIZE)) || DEFAULT_SIZE;
  } catch {
    size.value = DEFAULT_SIZE;
  }
  size.addEventListener("input", () => {
    render();
    if (editing) return;
    try {
      localStorage.setItem(SIZE, size.value);
    } catch {
      // Blocked storage only loses what would be remembered.
    }
  });
  field.addEventListener("input", () => {
    render();
    lift();
  });
  // Enter starts a new line.
  field.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) button.click();
  });
  button.addEventListener("click", () => {
    if (editing && !editing.apply(note())) return;
    panel.hidePopover();
  });
  byId("note-cancel").addEventListener("click", () => {
    clear();
    panel.hidePopover();
  });
  panel.addEventListener("toggle", lift);
  visualViewport.addEventListener("resize", lift);
  visualViewport.addEventListener("scroll", lift);
  render();

  const note = () => ({ text: clean(field.value), size: Number(size.value) });
  return {
    edit(stroke, apply) {
      editing = { apply, draft: field.value, size: size.value };
      field.value = stroke.text;
      size.value = Math.round(stroke.width);
      button.textContent = "Apply";
      render();
      this.open();
    },
    endEdit() {
      if (!editing) return false;
      field.value = editing.draft;
      size.value = editing.size;
      editing = null;
      button.textContent = "Place text";
      render();
      return true;
    },
    /** The text waiting to be placed and its size in points, or `""` if there is none. */
    note,
    clear,
    /** Puts back in the field a text that has to be placed again, unless another is being written. */
    restore(value) {
      if (!value || clean(field.value)) return;
      field.value = value;
      render();
      lift();
    },
    lift,
    /** Opens the panel to write, which brings up the keyboard if a tap asks for it. */
    open() {
      panel.showPopover();
      field.focus({ preventScroll: true });
    },
  };
}
