import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const listen = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (...args: unknown[]) => listen(...args) }));

import { chooseBackend, createDemoBackend, DEMO_CLEAR, DEMO_CLIPS, DEMO_ENTRIES, tauriBackend, type Kind } from "./ipc";

const KINDS: Kind[] = ["app", "file", "folder", "calculator", "web", "system", "clipboard", "command"];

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

  it("finds sample items by every query word, ignoring case and diacritics", async () => {
    const backend = createDemoBackend(now);
    expect((await backend.search("quit")).map((item) => item.title)).toEqual(["Quit quickbar"]);
    expect((await backend.search("SCOALA rap")).map((item) => item.title)).toEqual(["Raport Școală.docx"]);
    expect(await backend.search("nothing matches this")).toEqual([]);
  });

  it("lists executed items as recent for an empty query, newest first", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.search("")).toEqual([]);
    await backend.execute("app:chrome", false);
    await backend.execute("cmd:quit", false);
    await backend.execute("app:chrome", false);
    expect((await backend.search("  ")).map((item) => item.id)).toEqual(["app:chrome", "cmd:quit"]);
  });

  it("lists the clipboard samples, newest first, only for a clip query", async () => {
    const backend = createDemoBackend(now);
    const all = DEMO_CLIPS.map((entry) => entry.item);
    expect(all.length).toBeGreaterThan(1);
    expect(all.every((item) => item.kind === "clipboard")).toBe(true);
    expect(all.every((item) => item.subtitle.startsWith(`${item.title.length} characters · copied `))).toBe(true);
    expect(await backend.search("clip")).toEqual(all);
    expect(await backend.search("  Clipboard ")).toEqual(all);
    for (const other of ["clips", "calendar", "clipboard inv", "zzz clip"]) {
      expect(await backend.search(other)).toEqual([]);
    }
  });

  it("filters the clipboard samples by every word after clip, ignoring case and diacritics", async () => {
    const backend = createDemoBackend(now);
    expect((await backend.search("clip INV 2024")).map((item) => item.id)).toEqual(["clip:invoice"]);
    expect((await backend.search("clip scolii")).map((item) => item.id)).toEqual(["clip:address"]);
    expect(await backend.search("clip nothing matches this")).toEqual([]);
  });

  it("copies a clipboard sample without learning it", async () => {
    const backend = createDemoBackend(now);
    expect(await backend.execute("clip:invoice", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(await backend.search("")).toEqual([]);
  });

  it("lists Clear clipboard history for a clear clipboard query and empties this backend's samples", async () => {
    const backend = createDemoBackend(now);
    const other = createDemoBackend(now);
    expect(DEMO_CLEAR.item.id).toBe("cmd:clear-clipboard");
    for (const query of ["clear", "Clear Clipboard History", "clear clip"]) {
      expect(await backend.search(query)).toEqual([DEMO_CLEAR.item]);
    }
    for (const query of ["o", "clipboard clear", "chrome"]) {
      expect((await backend.search(query)).map((item) => item.id)).not.toContain("cmd:clear-clipboard");
    }
    expect((await backend.search("clip")).length).toBe(DEMO_CLIPS.length);
    expect(await backend.execute("cmd:clear-clipboard", false)).toEqual({ status: "done", message: null, keepOpen: false });
    expect(await backend.search("clip")).toEqual([]);
    expect((await other.search("clip")).length).toBe(DEMO_CLIPS.length);
    expect((await backend.search("")).map((item) => item.id)).toEqual(["cmd:clear-clipboard"]);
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
