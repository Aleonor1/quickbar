import type { Backend, Kind, ResultItem } from "./ipc";

export const HINT = "Type to search apps, files, and commands";
const NO_RESULTS = "No results";
const KEYS = "Enter open · Shift+Enter alternate · Esc close";
/** After a confirm question, Enter and clicks are ignored this long, so a double tap never confirms. */
export const CONFIRM_PAUSE_MS = 600;

// Pixel sizes, the same as in style.css.
export const INPUT_HEIGHT = 56;
export const ROW_HEIGHT = 48;
export const FOOTER_HEIGHT = 28;
/** A group header on the empty bar (QB-18). */
export const HEADER_HEIGHT = 24;
const MAX_ROWS = 8;
/** The panel's 1 px border and the 8 px margin that leaves room for its shadow. */
export const PANEL_CHROME = 2 * 1 + 2 * 8;

const GLYPHS: Record<Kind, string> = {
  app: "A",
  file: "F",
  folder: "D",
  calculator: "=",
  web: "W",
  system: "S",
  clipboard: "C",
  command: ">",
  window: "T",
};

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

/** The row's decorative picture: the item's own icon, or the glyph of its kind when it has none or the icon fails to load. */
function picture(item: ResultItem): HTMLElement {
  const glyph = element("span", "glyph", GLYPHS[item.kind]);
  glyph.setAttribute("aria-hidden", "true");
  if (!item.icon) return glyph;
  const icon = element("img", "icon");
  icon.alt = "";
  icon.setAttribute("aria-hidden", "true");
  icon.addEventListener("error", () => icon.replaceWith(glyph));
  icon.src = item.icon;
  return icon;
}

/** Renders the launcher into `root` and drives it through `backend`. */
export function mountApp(root: HTMLElement, backend: Backend): void {
  const input = element("input", "search");
  input.type = "search";
  input.placeholder = "Search apps, files, and commands";
  // A combobox whose listbox popup is driven by aria-activedescendant.
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-label", "Search");
  input.setAttribute("aria-controls", "results");
  input.setAttribute("aria-autocomplete", "list");
  input.autocomplete = "off";
  input.spellcheck = false;
  const list = element("ul", "results");
  list.id = "results";
  list.setAttribute("role", "listbox");
  list.setAttribute("aria-label", "Results");
  // Pressing a row must not take the focus away from the input.
  list.addEventListener("mousedown", (event) => event.preventDefault());
  const empty = element("div", "empty");
  const body = element("div", "body");
  body.append(list, empty);
  const footer = element("footer", "footer");
  footer.setAttribute("aria-live", "polite");
  const panel = element("div", "panel");
  panel.append(input, body, footer);
  root.replaceChildren(panel);

  let results: ResultItem[] = [];
  let options: HTMLElement[] = [];
  let shownQuery: string | null = null;
  let selected = 0;
  let latest = 0;
  let running = false;
  // Activations wait for the next show after a run that hid the window.
  let hidden = false;
  // Index updates do not search while the shell reports the window hidden; the next show searches.
  let offScreen = false;
  // Activations are ignored until this time (Date.now()) after a confirm question.
  let pauseUntil = 0;

  const showMessage = (message: string | null) => {
    footer.textContent = message ?? KEYS;
  };
  const fail = (error: unknown) => showMessage(error instanceof Error ? error.message : String(error));

  function select(index: number) {
    selected = index;
    options.forEach((row, i) => row.setAttribute("aria-selected", String(i === index)));
    const row = options[index];
    if (row) {
      input.setAttribute("aria-activedescendant", row.id);
      // The first option of a group brings its header into view too (QB-23), so index 0 shows the list's top.
      const members = row.parentElement;
      if (members?.getAttribute("role") === "group" && row.previousElementSibling === null) {
        members.previousElementSibling?.scrollIntoView({ block: "nearest" });
      }
      row.scrollIntoView({ block: "nearest" });
    } else {
      input.removeAttribute("aria-activedescendant");
    }
  }

  // The shell sizes the window after each render, and a short window scrolls the list differently: once it
  // has its height, the selected option and its group header are brought into view again (QB-23).
  window.addEventListener("resize", () => select(selected));

  function row(item: ResultItem, index: number) {
    const li = element("li", "row");
    li.id = `result-${index}`;
    li.setAttribute("role", "option");
    const text = element("span", "text");
    text.append(element("span", "title", item.title), element("span", "subtitle", item.subtitle));
    li.append(picture(item), text);
    li.addEventListener("mousemove", () => select(index));
    li.addEventListener("click", () => void run(index, false));
    return li;
  }

  /** A named group of `rows` under a header that is no option. */
  function group(name: string, rows: HTMLElement[]) {
    const header = element("div", "group-header", name);
    // The group's own name says it; the header only shows it.
    header.setAttribute("aria-hidden", "true");
    const members = element("ul", "group-rows");
    members.setAttribute("role", "group");
    members.setAttribute("aria-label", name);
    members.append(...rows);
    const li = element("li", "group");
    li.setAttribute("role", "none");
    li.append(header, members);
    return li;
  }

  /** How many leading results form the Clipboard group: on the empty bar only, and only when Recent has rows too. */
  function clipGroupSize() {
    if (shownQuery?.trim() !== "") return 0;
    const clips = results.findIndex((r) => r.kind !== "clipboard");
    return clips > 0 ? clips : 0;
  }

  /** Shows `results`, selecting `keepId` when it is still there, else row 0. */
  function render(keepId?: string) {
    options = results.map(row);
    const clips = clipGroupSize();
    const headers = clips ? 2 : 0;
    list.replaceChildren(
      ...(clips ? [group("Clipboard", options.slice(0, clips)), group("Recent", options.slice(clips))] : options),
    );
    // An empty listbox is invalid ARIA, so it is hidden while empty.
    list.hidden = results.length === 0;
    input.setAttribute("aria-expanded", String(results.length > 0));
    empty.hidden = results.length > 0;
    empty.textContent = results.length ? "" : input.value.trim() ? NO_RESULTS : HINT;
    select(Math.max(keepId === undefined ? -1 : results.findIndex((r) => r.id === keepId), 0));
    // The list scrolls past eight rows, headers included.
    const listHeight = results.length
      ? Math.min(results.length * ROW_HEIGHT + headers * HEADER_HEIGHT, MAX_ROWS * ROW_HEIGHT)
      : ROW_HEIGHT;
    void backend.resize(PANEL_CHROME + INPUT_HEIGHT + listHeight + FOOTER_HEIGHT);
  }

  async function search() {
    const request = ++latest;
    const query = input.value;
    try {
      const found = await backend.search(query);
      // A slow older response never overwrites a newer one.
      if (request !== latest) return;
      // A re-run of the same query (an index update) keeps the selection.
      const keepId = query === shownQuery ? results[selected]?.id : undefined;
      shownQuery = query;
      results = found;
      render(keepId);
    } catch (error) {
      fail(error);
    }
  }

  async function run(index: number, alt: boolean) {
    const item = results[index];
    // Every activation (Enter or click) comes through here. It is ignored, not
    // counted, while a run is in flight (it would confirm a confirm item before
    // its question is shown), after a run that hid the window until the next
    // show, and just after a confirm question, so a double tap never confirms.
    if (!item || running || hidden || Date.now() < pauseUntil) return;
    running = true;
    try {
      const result = await backend.execute(item.id, alt);
      if (result.status === "done" && !result.keepOpen) {
        hidden = true;
        await backend.hide();
      } else {
        if (result.status === "confirm") pauseUntil = Date.now() + CONFIRM_PAUSE_MS;
        showMessage(result.message);
      }
    } catch (error) {
      fail(error);
    } finally {
      running = false;
    }
  }

  function reset() {
    // A show always starts at row 0, and the query is new.
    shownQuery = null;
    hidden = false;
    offScreen = false;
    pauseUntil = 0;
    input.value = "";
    showMessage(null);
    input.focus();
    void search();
  }

  input.addEventListener("input", () => {
    pauseUntil = 0;
    showMessage(null);
    void search();
  });
  input.addEventListener("keydown", (event) => {
    const count = results.length;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (count) select((selected + (event.key === "ArrowDown" ? 1 : count - 1)) % count);
    } else if (event.key === "Enter") {
      event.preventDefault();
      // A held Enter repeats keydown; only a fresh press runs.
      if (!event.repeat) void run(selected, event.shiftKey || event.ctrlKey);
    } else if (event.key === "Escape") {
      event.preventDefault();
      if (input.value) reset();
      else void backend.hide();
    }
  });
  backend.on("shown", reset);
  backend.on("hidden", () => {
    offScreen = true;
  });
  backend.on("index-updated", () => {
    if (!offScreen) void search();
  });
  reset();
}
