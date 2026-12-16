import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const listen = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (...args: unknown[]) => listen(...args) }));

import {
  chooseBackend,
  createDemoBackend,
  DEMO_CLEAR,
  DEMO_CLIPS,
  DEMO_ENTRIES,
  DEMO_UPDATE,
  tauriBackend,
  type Kind,
} from "./ipc";

const KINDS: Kind[] = ["app", "file", "folder", "calculator", "web", "system", "clipboard", "command", "window"];
/** What the demo's empty bar lists before anything ran: the sample copies, newest first. */
const CLIP_ITEMS = DEMO_CLIPS.map((entry) => entry.item);

function clipEntry(id: string) {
  return { item: { id, title: id, subtitle: `${id.length} characters · copied 3 d ago`, kind: "clipboard" as const, icon: null } };
}

afterEach(() => {
  delete window.__TAURI_INTERNALS__;
  delete window.__quickbarDemo;
  invoke.mockReset();
  listen.mockReset();
});

describe("chooseBackend", () => {
  it("uses the demo backend in a plain browser", () => {
    const backend = chooseBackend();
    expect(backend).not.toBe(tauriBackend);
    expect(window.__quickbarDemo).toBeDefined();
  });

  it("starts the demo with no clipboard copies when the page URL says clips=none (QB-23)", async () => {
    window.history.replaceState(null, "", "/?clips=none");
    try {
      const backend = chooseBackend();
      expect(await backend.search("")).toEqual([]);
      expect(await backend.search("clip")).toHaveLength(1);
    } finally {
      window.history.replaceState(null, "", "/");
    }
    expect(await chooseBackend().search("")).toEqual(CLIP_ITEMS);
  });

  it("uses the Tauri backend inside the app", () => {
    window.__TAURI_INTERNALS__ = {};
    expect(chooseBackend()).toBe(tauriBackend);
    expect(window.__quickbarDemo).toBeUndefined();
  });
});

describe("tauriBackend", () => {
  it("calls the shell commands", async () => {
    invoke.mockResolvedValueOnce([{ id: "cmd:quit" }]);
    expect(await tauriBackend.search("quit")).toEqual([{ id: "cmd:quit" }]);
    expect(invoke).toHaveBeenLastCalledWith("search", { query: "quit" });

    invoke.mockResolvedValueOnce({ status: "done", message: null, keepOpen: false });
    expect(await tauriBackend.execute("cmd:quit", true)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(invoke).toHaveBeenLastCalledWith("execute", { id: "cmd:quit", alt: true });

    await tauriBackend.hide();
    expect(invoke).toHaveBeenLastCalledWith("hide_window");
    await tauriBackend.resize(140);
    expect(invoke).toHaveBeenLastCalledWith("resize_window", { height: 140 });
  });

  it("listens to the quickbar events", async () => {
    listen.mockResolvedValue(() => {});
    const handler = vi.fn();
    tauriBackend.on("shown", handler);
    tauriBackend.on("index-updated", handler);
    expect(listen.mock.calls.map((call) => call[0])).toEqual(["quickbar://shown", "quickbar://index-updated"]);
    listen.mock.calls[0][1]({ payload: null });
    expect(handler).toHaveBeenCalledTimes(1);
  });
});

describe("demo backend", () => {
  let clock = 0;
  const now = () => clock;
  beforeEach(() => {
    clock = 1_000_000;
  });

  it("has every kind, a confirm, and an alternate action in its sample data", () => {
    const kinds = new Set(DEMO_ENTRIES.map((entry) => entry.item.kind));
    expect([...kinds].sort()).toEqual([...KINDS].sort());
    expect(DEMO_ENTRIES.some((entry) => entry.confirm)).toBe(true);
    expect(DEMO_ENTRIES.some((entry) => entry.alt)).toBe(true);
  });

  it("gives some sample apps an icon and leaves an app and every other kind without one", async () => {
    const apps = DEMO_ENTRIES.filter((entry) => entry.item.kind === "app");
    const withIcon = apps.filter((entry) => entry.item.icon !== null);
    expect(withIcon.map((entry) => entry.item.id)).toEqual(["app:code", "app:chrome"]);
    for (const entry of withIcon) expect(entry.item.icon).toMatch(/^data:image\/svg\+xml,%3Csvg%20/);
    expect(apps.find((entry) => entry.item.id === "app:broken")!.item.icon).toBeNull();
    const others = [...DEMO_ENTRIES, ...DEMO_CLIPS, DEMO_CLEAR].filter(
      (entry) => entry.item.kind !== "app" && entry.item.kind !== "window",
    );
    expect(others.every((entry) => entry.item.icon === null)).toBe(true);
    const backend = createDemoBackend(now);
    expect((await backend.search("visual"))[0]).toEqual(withIcon[0].item);
  });

  it("gives the sample Excel and Chrome windows their program's icon and Paint's window none", () => {
    const icon = (id: string) => DEMO_ENTRIES.find((entry) => entry.item.id === id)!.item.icon;
    expect(icon("win:1a2b")).toMatch(/^data:image\/svg\+xml,%3Csvg%20/);
    expect(icon("win:3c4d")).toBe(icon("app:chrome"));
    expect(icon("win:5e6f")).toBeNull();
  });

  it("finds sample items by every query word, ignoring case and diacritics", async () => {
    const backend = createDemoBackend(now);
    const titles = async (query: string) => (await backend.search(query)).map((item) => item.title);
    expect(await titles("quit")).toEqual(["Quit quickbar", 'Search Google for "quit"']);
    expect(await titles("SCOALA rap")).toEqual(["Raport Școală.docx", 'Search Google for "SCOALA rap"']);
    expect(await titles("nothing matches this")).toEqual(['Search Google for "nothing matches this"']);
  });

  it("ends every non-empty search with a web fallback that carries the text as typed", async () => {
    const backend = createDemoBackend(now);
    const last = async (query: string) => (await backend.search(query)).at(-1)!;
    expect(await last("  Ce mai  Faci & 100%  ")).toEqual({
      id: "web:search",
      title: 'Search Google for "Ce mai  Faci & 100%"',
      subtitle: "www.google.com",
      kind: "web",
      icon: null,
    });
    expect((await backend.search("restart")).map((item) => item.id)).toEqual(["sys:restart", "web:search"]);
    expect(await backend.search("")).toEqual(CLIP_ITEMS);
    expect(await backend.search("   ")).toEqual(CLIP_ITEMS);
  });

  it("runs the web fallback at once and does not list it as recent", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.execute("web:search", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(await backend.search("")).toEqual(CLIP_ITEMS);
  });

  it("lists executed items as recent for an empty query, newest first", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.search("")).toEqual(CLIP_ITEMS);
    await backend.execute("app:chrome", false);
    await backend.execute("cmd:quit", false);
    await backend.execute("app:chrome", false);
    expect((await backend.search("  ")).slice(CLIP_ITEMS.length).map((item) => item.id)).toEqual(["app:chrome", "cmd:quit"]);
  });

  // QB-18: the empty bar, as the core lists it.
  it("lists the newest sample copies, at most 10, then the recent entries on the empty bar", async () => {
    const backend = createDemoBackend(now);
    expect(CLIP_ITEMS.map((item) => item.id)).toEqual(["clip:invoice", "clip:ssh", "clip:address"]);
    await backend.execute("cmd:quit", false);
    expect((await backend.search("")).map((item) => item.id)).toEqual([...CLIP_ITEMS.map((item) => item.id), "cmd:quit"]);
    // Executing a listed copy copies and hides, and is not learned.
    expect(await backend.execute("clip:ssh", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect((await backend.search("")).map((item) => item.id)).toEqual([...CLIP_ITEMS.map((item) => item.id), "cmd:quit"]);

    const extra = Array.from({ length: 9 }, (_, i) => clipEntry(`clip:extra${i}`));
    DEMO_CLIPS.push(...extra);
    try {
      const many = createDemoBackend(now);
      const listed = (await many.search("")).map((item) => item.id);
      expect(listed).toEqual(DEMO_CLIPS.slice(0, 10).map((entry) => entry.item.id));
    } finally {
      DEMO_CLIPS.splice(-extra.length);
    }
    expect(DEMO_CLIPS).toHaveLength(3);
  });

  it("lists the clipboard samples, newest first, only for a clip query", async () => {
    const backend = createDemoBackend(now);
    const WEB = "web:search";
    const all = DEMO_CLIPS.map((entry) => entry.item);
    expect(all.length).toBeGreaterThan(1);
    expect(all.every((item) => item.kind === "clipboard")).toBe(true);
    expect(all.every((item) => item.subtitle.startsWith(`${item.title.length} characters · copied `))).toBe(true);
    expect(await backend.search("clip")).toEqual([...all, expect.objectContaining({ id: WEB })]);
    expect((await backend.search("  Clipboard ")).slice(0, -1)).toEqual(all);
    for (const other of ["clips", "calendar", "clipboard inv", "zzz clip"]) {
      expect((await backend.search(other)).map((item) => item.id)).toEqual([WEB]);
    }
  });

  it("filters the clipboard samples by every word after clip, ignoring case and diacritics", async () => {
    const backend = createDemoBackend(now);
    expect((await backend.search("clip INV 2024")).map((item) => item.id)).toEqual(["clip:invoice", "web:search"]);
    expect((await backend.search("clip scolii")).map((item) => item.id)).toEqual(["clip:address", "web:search"]);
    expect((await backend.search("clip nothing matches this")).map((item) => item.id)).toEqual(["web:search"]);
  });

  it("copies a clipboard sample without learning it", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.execute("clip:invoice", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(await backend.search("")).toEqual(CLIP_ITEMS);
  });

  it("lists Clear clipboard history for a clear clipboard query and empties this backend's samples", async () => {
    const backend = createDemoBackend(now);
    const other = createDemoBackend(now);
    expect(DEMO_CLEAR.item.id).toBe("cmd:clear-clipboard");
    for (const query of ["clear", "Clear Clipboard History", "clear clip"]) {
      expect((await backend.search(query)).slice(0, -1)).toEqual([DEMO_CLEAR.item]);
    }
    for (const query of ["o", "clipboard clear", "chrome"]) {
      expect((await backend.search(query)).map((item) => item.id)).not.toContain("cmd:clear-clipboard");
    }
    expect((await backend.search("clip")).length).toBe(DEMO_CLIPS.length + 1);
    expect(await backend.execute("cmd:clear-clipboard", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect((await backend.search("clip")).map((item) => item.id)).toEqual(["web:search"]);
    expect((await other.search("clip")).length).toBe(DEMO_CLIPS.length + 1);
    expect((await backend.search("")).map((item) => item.id)).toEqual(["cmd:clear-clipboard"]);
  });

  it("lists Check for quickbar updates for update and check queries, and answers it in the footer with the bar open", async () => {
    const backend = createDemoBackend(now);
    const emptyBar = async () => (await backend.search("")).map((item) => item.id);
    // The row is not an empty-bar entry of its own.
    expect(await emptyBar()).not.toContain("cmd:update");
    expect(DEMO_UPDATE.item).toEqual({
      id: "cmd:update",
      title: "Check for quickbar updates",
      subtitle: "quickbar 0.3.0",
      kind: "command",
      icon: null,
    });
    for (const query of ["update", "Updates", "check for", "Check for quickbar updates"]) {
      expect((await backend.search(query)).slice(0, -1)).toEqual([DEMO_UPDATE.item]);
    }
    // Other queries keep their results, as the clear command does, and only whole words match.
    for (const query of ["quickbar", "o", "chrome", "checkbook", "updated", "checking"]) {
      expect((await backend.search(query)).map((item) => item.id)).not.toContain("cmd:update");
    }
    expect(await backend.execute("cmd:update", false)).toEqual({
      status: "done",
      message: "quickbar 0.3.0 is up to date.",
      keepOpen: true,
    });
    // Once run, it is a recent entry: the only one, after the copies.
    expect((await emptyBar()).filter((id) => !id.startsWith("clip:"))).toEqual(["cmd:update"]);
  });

  it("asks for confirmation and runs on a second execute within 5 seconds", async () => {
    const backend = createDemoBackend(now);
    const restart = DEMO_ENTRIES.find((entry) => entry.confirm)!;
    const ask = { status: "confirm", message: restart.confirm, keepOpen: true };
    expect(await backend.execute(restart.item.id, false)).toEqual(ask);
    clock += 4_000;
    expect(await backend.execute(restart.item.id, false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(await backend.execute(restart.item.id, false)).toEqual(ask);
    clock += 6_000;
    expect(await backend.execute(restart.item.id, false)).toEqual(ask);
  });

  it("drops a pending confirm when the query changes", async () => {
    const backend = createDemoBackend(now);
    const ask = { status: "confirm", message: "Press Enter again to restart", keepOpen: true };
    await backend.search("restart");
    expect(await backend.execute("sys:restart", false)).toEqual(ask);
    await backend.search("restartx");
    await backend.search("Restart");
    expect(await backend.execute("sys:restart", false)).toEqual(ask);
    await backend.search(" restart ");
    expect(await backend.execute("sys:restart", false)).toEqual({ status: "done", message: null, keepOpen: false });
  });

  it("lists the open Excel window above the Excel app, as the core's boost ranks it", async () => {
    const backend = createDemoBackend(now);
    const rows = async (query: string) => (await backend.search(query)).map((r) => [r.id, r.title, r.subtitle, r.kind]);
    expect(await rows("excel")).toEqual([
      ["win:1a2b", "Book1 - Excel", "Window · EXCEL.EXE", "window"],
      ["app:excel", "Excel", "Application", "app"],
      ["web:search", 'Search Google for "excel"', "www.google.com", "web"],
    ]);
    expect((await rows("pull requests"))[0]).toEqual(["win:3c4d", "Pull requests · GitHub", "Window · chrome.exe", "window"]);
  });

  it("switches to a window without listing it as recent, and a closed sample window says so", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.execute("win:1a2b", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect((await backend.search("")).filter((item) => item.id.startsWith("win:"))).toEqual([]);
    expect(await backend.execute("win:5e6f", false)).toEqual({
      status: "error",
      message: "That window is closed. Search again.",
      keepOpen: true,
    });
  });

  it("reports errors and unknown ids", async () => {
    const backend = createDemoBackend(now);
    const broken = DEMO_ENTRIES.find((entry) => entry.error)!;
    expect(await backend.execute(broken.item.id, false)).toEqual({ status: "error", message: broken.error, keepOpen: true });
    expect(await backend.execute("missing", false)).toEqual({
      status: "error",
      message: "That result is gone. Search again.",
      keepOpen: true,
    });
  });

  it("records every call and lets tests emit events", async () => {
    const backend = createDemoBackend(now);
    const shown = vi.fn();
    backend.on("shown", shown);
    backend.on("index-updated", vi.fn());
    await backend.search("quit");
    await backend.execute("cmd:quit", false);
    await backend.execute("file:raport", true);
    await backend.hide();
    await backend.resize(120);
    expect(window.__quickbarDemo!.calls).toEqual([
      { method: "search", args: ["quit"] },
      { method: "execute", args: ["cmd:quit", false] },
      { method: "execute", args: ["file:raport", true] },
      { method: "hide", args: [] },
      { method: "resize", args: [120] },
    ]);
    window.__quickbarDemo!.emit("shown");
    expect(shown).toHaveBeenCalledTimes(1);
  });
});
