import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CONFIRM_PAUSE_MS,
  FOOTER_HEIGHT,
  HEADER_HEIGHT,
  HINT,
  INPUT_HEIGHT,
  mountApp,
  PANEL_CHROME,
  ROW_HEIGHT,
} from "./app";
import type { Backend, BackendEvent, ExecuteResult, ResultItem } from "./ipc";

function item(id: string, title = id, kind: ResultItem["kind"] = "app"): ResultItem {
  return { id, title, subtitle: `${title} subtitle`, kind, icon: null };
}

const done: ExecuteResult = { status: "done", message: null, keepOpen: false };
const confirm: ExecuteResult = { status: "confirm", message: "Press Enter again to restart", keepOpen: true };

/** A backend whose searches resolve from `results`, or by hand when `manual` is set. */
function fakeBackend(results: Record<string, ResultItem[]> = {}) {
  const handlers: Partial<Record<BackendEvent, () => void>> = {};
  const pending: { query: string; resolve: (items: ResultItem[]) => void }[] = [];
  const state = { manual: false };
  const backend = {
    search: vi.fn((query: string) =>
      state.manual
        ? new Promise<ResultItem[]>((resolve) => pending.push({ query, resolve }))
        : Promise.resolve(results[query] ?? []),
    ),
    execute: vi.fn(async (_id: string, _alt: boolean): Promise<ExecuteResult> => done),
    hide: vi.fn(async () => {}),
    resize: vi.fn(async (_height: number) => {}),
    on: vi.fn((event: BackendEvent, handler: () => void) => {
      handlers[event] = handler;
    }),
  } satisfies Backend;
  return { backend, handlers, pending, state };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

async function mount(results: Record<string, ResultItem[]> = {}) {
  const fake = fakeBackend(results);
  const root = document.createElement("div");
  document.body.replaceChildren(root);
  mountApp(root, fake.backend);
  await flush();
  const input = root.querySelector("input")!;
  const type = async (text: string) => {
    input.value = text;
    input.dispatchEvent(new Event("input"));
    await flush();
  };
  const press = async (key: string, init: KeyboardEventInit = {}) => {
    input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
    await flush();
  };
  const rows = () => [...root.querySelectorAll<HTMLElement>('[role="option"]')];
  const selected = () => rows().findIndex((row) => row.getAttribute("aria-selected") === "true");
  const footer = () => root.querySelector("footer")!.textContent;
  const listText = () => root.querySelector('[role="listbox"]')!.parentElement!.textContent;
  return { ...fake, root, input, type, press, rows, selected, footer, listText };
}

const three = [item("a"), item("b"), item("c")];

afterEach(() => {
  vi.useRealTimers();
});

beforeEach(() => {
  Element.prototype.scrollIntoView = vi.fn();
});

describe("search box", () => {
  it("renders a focused search box and asks for the recent items", async () => {
    const ui = await mount();
    expect(ui.input.getAttribute("aria-label")).toBe("Search");
    expect(ui.input.placeholder).toBe("Search apps, files, and commands");
    expect(document.activeElement).toBe(ui.input);
    expect(ui.backend.search).toHaveBeenCalledWith("");
  });

  it("shows the hint for an empty query with no recent items", async () => {
    const ui = await mount();
    expect(ui.rows()).toHaveLength(0);
    expect(ui.listText()).toContain(HINT);
    expect(HINT).toBe("Type to search apps, files, and commands");
  });

  it("shows recent items for an empty query", async () => {
    const ui = await mount({ "": [item("app:chrome", "Google Chrome")] });
    expect(ui.rows().map((row) => row.textContent)).toEqual(["AGoogle ChromeGoogle Chrome subtitle"]);
    expect(ui.listText()).not.toContain(HINT);
  });

  it("lists Quit quickbar for quit, with a glyph by kind", async () => {
    const ui = await mount({ quit: [item("cmd:quit", "Quit quickbar", "command")] });
    await ui.type("quit");
    expect(ui.backend.search).toHaveBeenLastCalledWith("quit");
    expect(ui.rows()).toHaveLength(1);
    expect(ui.rows()[0].querySelector(".title")!.textContent).toBe("Quit quickbar");
    expect(ui.rows()[0].querySelector(".glyph")!.textContent).toBe(">");
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledWith("cmd:quit", false);
  });

  it("shows No results when nothing matches", async () => {
    const ui = await mount();
    await ui.type("zzz");
    expect(ui.listText()).toContain("No results");
  });

  it("ignores a response older than the latest request", async () => {
    const ui = await mount();
    ui.state.manual = true;
    await ui.type("c");
    await ui.type("ch");
    const [older, newer] = ui.pending;
    expect([older.query, newer.query]).toEqual(["c", "ch"]);
    newer.resolve([item("chrome")]);
    await flush();
    older.resolve([item("calc"), item("code")]);
    await flush();
    expect(ui.rows().map((row) => row.querySelector(".title")!.textContent)).toEqual(["chrome"]);
  });

  it("re-runs the current query when an index is updated", async () => {
    const ui = await mount();
    await ui.type("ch");
    ui.handlers["index-updated"]!();
    await flush();
    expect(ui.backend.search).toHaveBeenLastCalledWith("ch");
    expect(ui.backend.search).toHaveBeenCalledTimes(3);
  });

  it("does not search on an index update while the window is hidden; the next show does", async () => {
    const ui = await mount();
    await ui.type("ch");
    ui.handlers.hidden!();
    ui.handlers["index-updated"]!();
    await flush();
    expect(ui.backend.search).toHaveBeenCalledTimes(2);
    ui.handlers.shown!();
    await flush();
    expect(ui.backend.search).toHaveBeenCalledTimes(3);
    expect(ui.backend.search).toHaveBeenLastCalledWith("");
    ui.handlers["index-updated"]!();
    await flush();
    expect(ui.backend.search).toHaveBeenCalledTimes(4);
  });

  it("shows a search failure in the footer", async () => {
    const ui = await mount();
    ui.backend.search.mockRejectedValueOnce(new Error("backend gone"));
    await ui.type("x");
    expect(ui.footer()).toContain("backend gone");
  });
});

describe("keyboard and mouse", () => {
  it("moves the selection with Up and Down, wrapping, and points the input at it", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    expect(ui.selected()).toBe(0);
    expect(ui.input.getAttribute("aria-activedescendant")).toBe(ui.rows()[0].id);
    await ui.press("ArrowDown");
    expect(ui.selected()).toBe(1);
    await ui.press("ArrowDown");
    await ui.press("ArrowDown");
    expect(ui.selected()).toBe(0);
    await ui.press("ArrowUp");
    expect(ui.selected()).toBe(2);
    expect(ui.input.getAttribute("aria-activedescendant")).toBe(ui.rows()[2].id);
    const scroll = vi.mocked(Element.prototype.scrollIntoView);
    expect(scroll).toHaveBeenLastCalledWith({ block: "nearest" });
    expect(scroll.mock.contexts.at(-1)).toBe(ui.rows()[2]);
  });

  it("runs the primary action on Enter and the alternate on Shift or Ctrl+Enter", async () => {
    const ui = await mount({ x: three });
    ui.backend.execute.mockResolvedValue({ ...done, keepOpen: true });
    await ui.type("x");
    await ui.press("ArrowDown");
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenLastCalledWith("b", false);
    await ui.press("Enter", { shiftKey: true });
    expect(ui.backend.execute).toHaveBeenLastCalledWith("b", true);
    await ui.press("Enter", { ctrlKey: true });
    expect(ui.backend.execute).toHaveBeenLastCalledWith("b", true);
  });

  it("runs once while an execute is pending, and ignores a held Enter", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const ui = await mount({ x: three });
    await ui.type("x");
    let finish: (result: ExecuteResult) => void = () => {};
    ui.backend.execute.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)));
    await ui.press("Enter");
    await ui.press("Enter");
    ui.rows()[1].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    expect(ui.backend.execute).toHaveBeenCalledTimes(1);
    finish(confirm);
    await flush();
    vi.advanceTimersByTime(CONFIRM_PAUSE_MS);
    await ui.press("Enter", { repeat: true });
    expect(ui.backend.execute).toHaveBeenCalledTimes(1);
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledTimes(2);
  });

  it("keeps the selected result when the same query is searched again", async () => {
    const results = { x: [...three, item("d")], y: three };
    const ui = await mount(results);
    await ui.type("x");
    await ui.press("ArrowUp");
    expect(ui.selected()).toBe(3);
    results.x = [item("new"), ...results.x];
    ui.handlers["index-updated"]!();
    await flush();
    expect(ui.selected()).toBe(4);
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenLastCalledWith("d", false);
    results.x = three;
    ui.handlers["index-updated"]!();
    await flush();
    expect(ui.selected()).toBe(0);
    await ui.press("ArrowDown");
    await ui.type("y");
    expect(ui.selected()).toBe(0);
  });

  it("ignores Enter and clicks after a run that hid the window, until it is shown again", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    await ui.press("Enter");
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
    await ui.press("Enter");
    ui.rows()[1].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    expect(ui.backend.execute).toHaveBeenCalledTimes(1);
    ui.handlers.shown!();
    await flush();
    await ui.type("x");
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledTimes(2);
  });

  it("starts a fresh show at the first row even when the empty query is unchanged", async () => {
    const ui = await mount({ "": three });
    await ui.press("ArrowDown");
    expect(ui.selected()).toBe(1);
    await ui.press("Escape");
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
    ui.handlers.shown!();
    await flush();
    expect(ui.selected()).toBe(0);
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenLastCalledWith("a", false);
  });

  it("does nothing on Enter or arrows without results, and ignores other keys", async () => {
    const ui = await mount();
    await ui.press("ArrowDown");
    await ui.press("Enter");
    await ui.press("a");
    expect(ui.backend.execute).not.toHaveBeenCalled();
    expect(ui.backend.hide).not.toHaveBeenCalled();
  });

  it("selects on hover and runs on click", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.rows()[2].dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
    expect(ui.selected()).toBe(2);
    ui.rows()[1].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    expect(ui.backend.execute).toHaveBeenLastCalledWith("b", false);
  });

  it("keeps the focus in the input when a row is pressed", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    const press = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    ui.rows()[1].dispatchEvent(press);
    expect(press.defaultPrevented).toBe(true);
  });

  it("clears a non-empty query on Esc, and hides on an empty one", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    await ui.press("Escape");
    expect(ui.input.value).toBe("");
    expect(ui.backend.search).toHaveBeenLastCalledWith("");
    expect(ui.backend.hide).not.toHaveBeenCalled();
    await ui.press("Escape");
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
  });

  it("clears, focuses, and asks for recent items when the window is shown", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.input.blur();
    ui.backend.search.mockClear();
    ui.handlers.shown!();
    await flush();
    expect(ui.input.value).toBe("");
    expect(document.activeElement).toBe(ui.input);
    expect(ui.backend.search).toHaveBeenCalledWith("");
  });
});

describe("execute results", () => {
  it("shows a confirm message in the footer and keeps the window open", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.backend.execute.mockResolvedValueOnce({ status: "confirm", message: "Press Enter again to restart", keepOpen: true });
    await ui.press("Enter");
    expect(ui.footer()).toBe("Press Enter again to restart");
    expect(ui.backend.hide).not.toHaveBeenCalled();
  });

  it("ignores Enter and clicks for a moment after a confirm question, without extending the pause", async () => {
    // Well inside the engine's 5 s confirm window, so the pause never swallows it.
    expect(CONFIRM_PAUSE_MS).toBe(600);
    vi.useFakeTimers({ toFake: ["Date"] });
    const ui = await mount({ x: three });
    ui.backend.execute.mockResolvedValue(confirm);
    await ui.type("x");
    await ui.press("Enter");
    vi.advanceTimersByTime(300);
    ui.rows()[0].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    vi.advanceTimersByTime(CONFIRM_PAUSE_MS - 301);
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledTimes(1);
    expect(ui.footer()).toBe("Press Enter again to restart");
    vi.advanceTimersByTime(1);
    ui.rows()[0].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    expect(ui.backend.execute).toHaveBeenCalledTimes(2);
  });

  it("drops the confirm pause when the query changes or the window is shown", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const ui = await mount({ x: three, "": three });
    ui.backend.execute.mockResolvedValue(confirm);
    await ui.type("x");
    await ui.press("Enter");
    await ui.type("x");
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledTimes(2);
    ui.handlers.shown!();
    await flush();
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledTimes(3);
  });

  it("shows an error message in the footer", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.backend.execute.mockResolvedValueOnce({ status: "error", message: "Could not open a", keepOpen: true });
    await ui.press("Enter");
    expect(ui.footer()).toBe("Could not open a");
    expect(ui.backend.hide).not.toHaveBeenCalled();
  });

  it("shows an execute failure in the footer", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.backend.execute.mockRejectedValueOnce("invoke failed");
    await ui.press("Enter");
    expect(ui.footer()).toBe("invoke failed");
  });

  it("hides after done unless asked to keep open, then shows the message", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    await ui.press("Enter");
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
    ui.handlers.shown!();
    await flush();
    await ui.type("x");
    ui.backend.execute.mockResolvedValueOnce({ status: "done", message: "Settings reloaded", keepOpen: true });
    await ui.press("Enter");
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
    expect(ui.footer()).toBe("Settings reloaded");
  });

  it("shows the key hint again on the next keystroke", async () => {
    const ui = await mount({ x: three });
    await ui.type("x");
    ui.backend.execute.mockResolvedValueOnce({ status: "error", message: "Could not open a", keepOpen: true });
    await ui.press("Enter");
    await ui.type("xy");
    expect(ui.footer()).toBe("Enter open · Shift+Enter alternate · Esc close");
  });
});

describe("app icons", () => {
  const icon = "data:image/png;base64,iVBORw0KGgo=";
  const withIcon = (id: string, title: string, kind: ResultItem["kind"] = "app"): ResultItem => ({
    ...item(id, title, kind),
    icon,
  });

  it("shows a result's icon as a decorative image in the glyph's place", async () => {
    const ui = await mount({ "": [withIcon("app:code", "Visual Studio Code")] });
    const row = ui.rows()[0];
    const image = row.querySelector("img")!;
    expect(image.getAttribute("src")).toBe(icon);
    expect(image.className).toBe("icon");
    expect(image.getAttribute("alt")).toBe("");
    expect(image.getAttribute("aria-hidden")).toBe("true");
    expect(row.querySelector(".glyph")).toBeNull();
    expect(row.firstElementChild).toBe(image);
    expect(row.textContent).toBe("Visual Studio CodeVisual Studio Code subtitle");
  });

  it("keeps the glyph for a result without an icon", async () => {
    const ui = await mount({ "": [withIcon("app:code", "Visual Studio Code"), item("app:broken", "Broken")] });
    expect(ui.rows()[1].querySelector("img")).toBeNull();
    expect(ui.rows()[1].querySelector(".glyph")!.textContent).toBe("A");
    expect(ui.rows()[1].querySelector(".glyph")!.getAttribute("aria-hidden")).toBe("true");
  });

  it("shows the glyph again when the icon fails to load", async () => {
    const ui = await mount({ "": [withIcon("cmd:quit", "Quit quickbar", "command")] });
    ui.rows()[0].querySelector("img")!.dispatchEvent(new Event("error"));
    const row = ui.rows()[0];
    expect(row.querySelector("img")).toBeNull();
    expect(row.firstElementChild!.className).toBe("glyph");
    expect(row.firstElementChild!.textContent).toBe(">");
    expect(row.firstElementChild!.getAttribute("aria-hidden")).toBe("true");
  });
});

describe("window rows", () => {
  const book1: ResultItem = {
    id: "win:1a2b",
    title: "Book1 - Excel",
    subtitle: "Window · EXCEL.EXE",
    kind: "window",
    icon: null,
  };

  it("shows a window row with the T glyph, its title, and its subtitle", async () => {
    const ui = await mount({ excel: [book1, item("app:excel", "Excel")] });
    await ui.type("excel");
    const row = ui.rows()[0];
    expect(row.querySelector(".glyph")!.textContent).toBe("T");
    expect(row.querySelector(".title")!.textContent).toBe("Book1 - Excel");
    expect(row.querySelector(".subtitle")!.textContent).toBe("Window · EXCEL.EXE");
  });

  it("shows the program's icon on a window row, the T glyph without one, and the glyph again on an image error", async () => {
    const icon = "data:image/png;base64,iVBORw0KGgo=";
    const paint: ResultItem = { ...book1, id: "win:5e6f", title: "Untitled - Paint", icon: null };
    const ui = await mount({ excel: [{ ...book1, icon }, paint] });
    await ui.type("excel");
    const [withIcon, without] = ui.rows();
    expect(withIcon.querySelector("img.icon")!.getAttribute("src")).toBe(icon);
    expect(withIcon.querySelector(".glyph")).toBeNull();
    expect(without.querySelector("img")).toBeNull();
    expect(without.querySelector(".glyph")!.textContent).toBe("T");
    withIcon.querySelector("img")!.dispatchEvent(new Event("error"));
    expect(ui.rows()[0].querySelector("img")).toBeNull();
    expect(ui.rows()[0].querySelector(".glyph")!.textContent).toBe("T");
  });

  it("switches on Enter: execute first, then hide", async () => {
    const ui = await mount({ excel: [book1] });
    await ui.type("excel");
    const order: string[] = [];
    ui.backend.execute.mockImplementationOnce(async () => {
      order.push("execute");
      return done;
    });
    ui.backend.hide.mockImplementationOnce(async () => {
      order.push("hide");
    });
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenCalledWith("win:1a2b", false);
    expect(order).toEqual(["execute", "hide"]);
  });

  it("shows that the window closed and keeps the bar", async () => {
    const ui = await mount({ excel: [book1] });
    await ui.type("excel");
    ui.backend.execute.mockResolvedValueOnce({
      status: "error",
      message: "That window is closed. Search again.",
      keepOpen: true,
    });
    await ui.press("Enter");
    expect(ui.footer()).toBe("That window is closed. Search again.");
    expect(ui.backend.hide).not.toHaveBeenCalled();
    expect(ui.rows()).toHaveLength(1);
  });
});

describe("layout and accessibility", () => {
  it("requests a height that fits the input, the visible rows, and the footer", async () => {
    const many = Array.from({ length: 10 }, (_, i) => item(`r${i}`));
    const ui = await mount({ x: three, many });
    expect(ui.backend.resize).toHaveBeenLastCalledWith(PANEL_CHROME + INPUT_HEIGHT + ROW_HEIGHT + FOOTER_HEIGHT);
    await ui.type("x");
    expect(ui.backend.resize).toHaveBeenLastCalledWith(PANEL_CHROME + INPUT_HEIGHT + 3 * ROW_HEIGHT + FOOTER_HEIGHT);
    await ui.type("many");
    expect(ui.rows()).toHaveLength(10);
    expect(ui.backend.resize).toHaveBeenLastCalledWith(PANEL_CHROME + INPUT_HEIGHT + 8 * ROW_HEIGHT + FOOTER_HEIGHT);
    expect([INPUT_HEIGHT, ROW_HEIGHT, FOOTER_HEIGHT]).toEqual([56, 48, 28]);
  });

  it("is a combobox controlling a listbox of options", async () => {
    const ui = await mount({ x: three });
    expect(ui.input.getAttribute("role")).toBe("combobox");
    expect(ui.input.getAttribute("aria-expanded")).toBe("false");
    await ui.type("x");
    expect(ui.input.getAttribute("aria-expanded")).toBe("true");
    const listbox = ui.root.querySelector('[role="listbox"]')!;
    expect(listbox.id).toBe(ui.input.getAttribute("aria-controls"));
    expect(ui.rows().map((row) => row.getAttribute("aria-selected"))).toEqual(["true", "false", "false"]);
    await ui.type("zzz");
    expect(ui.input.getAttribute("aria-expanded")).toBe("false");
    expect(ui.input.hasAttribute("aria-activedescendant")).toBe(false);
  });
});

describe("empty bar groups (QB-18)", () => {
  const clips = [item("clip:1", "Newest copy", "clipboard"), item("clip:2", "Older copy", "clipboard")];
  const recent = [item("app:chrome", "Google Chrome"), item("cmd:quit", "Quit quickbar", "command")];
  const headers = (root: HTMLElement) => [...root.querySelectorAll(".group-header")].map((h) => h.textContent);
  const groups = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>('[role="group"]')];
  const height = (rows: number, headerCount: number) =>
    PANEL_CHROME + INPUT_HEIGHT + rows * ROW_HEIGHT + headerCount * HEADER_HEIGHT + FOOTER_HEIGHT;

  it("lists the clips under Clipboard and the rest under Recent, in named groups", async () => {
    const ui = await mount({ "": [...clips, ...recent] });
    expect(headers(ui.root)).toEqual(["Clipboard", "Recent"]);
    expect(groups(ui.root).map((g) => g.getAttribute("aria-label"))).toEqual(["Clipboard", "Recent"]);
    const options = groups(ui.root).map((g) => [...g.querySelectorAll('[role="option"]')].map((o) => o.id));
    expect(options).toEqual([
      ["result-0", "result-1"],
      ["result-2", "result-3"],
    ]);
    expect(ui.rows().map((row) => row.querySelector(".title")!.textContent)).toEqual([
      "Newest copy",
      "Older copy",
      "Google Chrome",
      "Quit quickbar",
    ]);
    // A header is no option and says nothing beyond its group's name.
    for (const header of ui.root.querySelectorAll(".group-header")) {
      expect(header.closest('[role="option"]')).toBeNull();
      expect(header.getAttribute("aria-hidden")).toBe("true");
    }
    expect(ui.input.getAttribute("aria-activedescendant")).toBe("result-0");
  });

  it("shows no header and no group with only recent items or only clips", async () => {
    for (const only of [recent, clips]) {
      const ui = await mount({ "": only });
      expect(headers(ui.root)).toEqual([]);
      expect(groups(ui.root)).toEqual([]);
      expect(ui.rows()).toHaveLength(2);
      expect(ui.backend.resize).toHaveBeenLastCalledWith(height(2, 0));
    }
  });

  it("moves over options only: Down from the last clip reaches the first recent item, Up from the first wraps", async () => {
    const ui = await mount({ "": [...clips, ...recent] });
    await ui.press("ArrowDown");
    await ui.press("ArrowDown");
    expect(ui.selected()).toBe(2);
    expect(ui.input.getAttribute("aria-activedescendant")).toBe(ui.rows()[2].id);
    // The selected option is kept in view.
    expect(vi.mocked(Element.prototype.scrollIntoView).mock.contexts.at(-1)).toBe(ui.rows()[2]);
    await ui.press("ArrowUp");
    await ui.press("ArrowUp");
    expect(ui.selected()).toBe(0);
    await ui.press("ArrowUp");
    expect(ui.selected()).toBe(3);
    expect(ui.input.getAttribute("aria-activedescendant")).toBe("result-3");
  });

  it("selects on hover and runs a clip on Enter and on click, then hides", async () => {
    const ui = await mount({ "": [...clips, ...recent] });
    await ui.press("Enter");
    expect(ui.backend.execute).toHaveBeenLastCalledWith("clip:1", false);
    expect(ui.backend.hide).toHaveBeenCalledTimes(1);
    ui.handlers.shown!();
    await flush();
    ui.rows()[1].dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
    expect(ui.selected()).toBe(1);
    ui.rows()[1].dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await flush();
    expect(ui.backend.execute).toHaveBeenLastCalledWith("clip:2", false);
    expect(ui.backend.hide).toHaveBeenCalledTimes(2);
  });

  it("counts the 24 px headers in the height, never above the 8-row list", async () => {
    expect(HEADER_HEIGHT).toBe(24);
    const many = (n: number, kind: ResultItem["kind"]) => Array.from({ length: n }, (_, i) => item(`${kind}:${i}`, `${kind} ${i}`, kind));
    const ui = await mount({
      "": [...clips, ...recent],
      "  ": [...many(3, "clipboard"), ...many(4, "app")],
    });
    expect(ui.backend.resize).toHaveBeenLastCalledWith(height(4, 2));
    // Seven rows and two headers fill the eight-row list exactly.
    await ui.type("  ");
    expect(headers(ui.root)).toEqual(["Clipboard", "Recent"]);
    expect(ui.backend.resize).toHaveBeenLastCalledWith(height(8, 0));
    const full = await mount({ "": [...many(10, "clipboard"), ...many(8, "app")] });
    expect(full.rows()).toHaveLength(18);
    expect(full.backend.resize).toHaveBeenLastCalledWith(height(8, 0));
  });

  it("scrolls a group's header into view with the first option of that group (QB-23)", async () => {
    const ui = await mount({ "": [...clips, ...recent] });
    const scroll = vi.mocked(Element.prototype.scrollIntoView);
    const [clipboardHeader, recentHeader] = [...ui.root.querySelectorAll(".group-header")];
    // Down to the first Recent option: its header, then the option.
    await ui.press("ArrowDown");
    scroll.mockClear();
    await ui.press("ArrowDown");
    expect(scroll.mock.contexts).toEqual([recentHeader, ui.rows()[2]]);
    // An option inside a group scrolls itself only.
    scroll.mockClear();
    await ui.press("ArrowDown");
    expect(scroll.mock.contexts).toEqual([ui.rows()[3]]);
    // Back to index 0 (wrap down from the last option): the Clipboard header comes into view.
    scroll.mockClear();
    await ui.press("ArrowDown");
    expect(ui.selected()).toBe(0);
    expect(scroll.mock.contexts).toEqual([clipboardHeader, ui.rows()[0]]);
  });

  it("scrolls the selected option into view again when the window is resized (QB-23)", async () => {
    const ui = await mount({ "": [...clips, ...recent] });
    const scroll = vi.mocked(Element.prototype.scrollIntoView);
    const [clipboardHeader] = [...ui.root.querySelectorAll(".group-header")];
    scroll.mockClear();
    window.dispatchEvent(new Event("resize"));
    // Earlier mounts of this file still listen on the window; this mount's listener ran last.
    expect(scroll.mock.contexts.slice(-2)).toEqual([clipboardHeader, ui.rows()[0]]);
    expect(ui.selected()).toBe(0);
  });

  it("scrolls the option only when the list has no groups", async () => {
    const ui = await mount({ "": recent });
    const scroll = vi.mocked(Element.prototype.scrollIntoView);
    scroll.mockClear();
    await ui.press("ArrowDown");
    expect(scroll.mock.contexts).toEqual([ui.rows()[1]]);
  });

  it("shows no header for a typed query", async () => {
    const ui = await mount({ "": [...clips, ...recent], c: [...clips, ...recent] });
    await ui.type("c");
    expect(ui.rows()).toHaveLength(4);
    expect(headers(ui.root)).toEqual([]);
    expect(groups(ui.root)).toEqual([]);
    expect(ui.backend.resize).toHaveBeenLastCalledWith(height(4, 0));
  });
});
