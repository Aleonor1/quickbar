// The one module the UI talks to the backend through. In the Tauri app it
// calls the Rust commands; in a plain browser it uses a demo backend.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Kind = "app" | "file" | "folder" | "calculator" | "web" | "system" | "clipboard" | "command";

export interface ResultItem {
  id: string;
  title: string;
  subtitle: string;
  kind: Kind;
  icon: string | null;
}

export interface ExecuteResult {
  status: "done" | "confirm" | "error";
  message: string | null;
  keepOpen: boolean;
}

/** `shown`: the window was just shown. `hidden`: it was just hidden. `index-updated`: a provider's index changed. */
export type BackendEvent = "shown" | "hidden" | "index-updated";

export interface Backend {
  search(query: string): Promise<ResultItem[]>;
  execute(id: string, alt: boolean): Promise<ExecuteResult>;
  hide(): Promise<void>;
  resize(height: number): Promise<void>;
  on(event: BackendEvent, handler: () => void): void;
}

export const tauriBackend: Backend = {
  search: (query) => invoke<ResultItem[]>("search", { query }),
  execute: (id, alt) => invoke<ExecuteResult>("execute", { id, alt }),
  hide: () => invoke<void>("hide_window"),
  resize: (height) => invoke<void>("resize_window", { height }),
  on: (event, handler) => {
    void listen(`quickbar://${event}`, () => handler());
  },
};

/** One sample result of the demo backend and how executing it behaves. */
export interface DemoEntry {
  item: ResultItem;
  confirm?: string;
  /** What the alternate action does (Shift+Enter). */
  alt?: string;
  error?: string;
}

function entry(id: string, kind: Kind, title: string, subtitle: string, more: Partial<DemoEntry> = {}): DemoEntry {
  return { item: { id, title, subtitle, kind, icon: null }, ...more };
}

export const DEMO_ENTRIES: DemoEntry[] = [
  entry("app:code", "app", "Visual Studio Code", "Application"),
  entry("app:chrome", "app", "Google Chrome", "Application"),
  entry("app:broken", "app", "Broken shortcut", "Application", { error: "Could not open Broken shortcut" }),
  entry("file:raport", "file", "Raport Școală.docx", "~/Documents", { alt: "Reveal in File Explorer" }),
  entry("folder:downloads", "folder", "Downloads", "~"),
  entry("calc", "calculator", "= 87", "Calculator · Enter to copy"),
  entry("web:github", "web", "Open github.com", "https://github.com"),
  entry("sys:restart", "system", "Restart", "System", { confirm: "Press Enter again to restart" }),
  entry("clip:notes", "clipboard", "Meeting notes for Monday", "24 characters · copied 2 min ago"),
  entry("cmd:quit", "command", "Quit quickbar", "quickbar command"),
  entry("cmd:settings", "command", "Open quickbar settings", "quickbar command"),
  entry("cmd:reload", "command", "Reload quickbar settings", "quickbar command"),
];

function clip(id: string, text: string, age: string): DemoEntry {
  return entry(id, "clipboard", text, `${text.length} characters · copied ${age}`);
}

/** Clipboard history samples, newest first; only a "clip" query lists them, as in the core. */
export const DEMO_CLIPS: DemoEntry[] = [
  clip("clip:invoice", "Invoice 2024-118 total 1250 EUR", "2 min ago"),
  clip("clip:ssh", "ssh deploy@build.example.com", "1 h ago"),
  clip("clip:address", "Strada Școlii 12, Cluj-Napoca", "3 d ago"),
];

/** The clear command: listed for "clear clipboard" queries only, so other queries keep their results. */
export const DEMO_CLEAR: DemoEntry = entry("cmd:clear-clipboard", "command", "Clear clipboard history", "quickbar command");

const ALL_ENTRIES = [...DEMO_ENTRIES, ...DEMO_CLIPS, DEMO_CLEAR];

const WEB_SEARCH_ID = "web:search";

/** The web fallback every non-empty query ends with, carrying the text as typed. */
const webSearch = (typed: string): ResultItem => ({
  id: WEB_SEARCH_ID,
  title: `Search Google for "${typed}"`,
  subtitle: "www.google.com",
  kind: "web",
  icon: null,
});

const fold = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** What follows "clip" in a clipboard query ("" for "clip" and "clipboard"); null for any other query. */
const clipFilter = (folded: string) =>
  folded === "clip" || folded === "clipboard" ? "" : folded.startsWith("clip ") ? folded.slice(5) : null;

/** A call the demo backend received, for tests and the UI tester. */
export interface DemoCall {
  method: "search" | "execute" | "hide" | "resize";
  args: unknown[];
}

export interface DemoControl {
  calls: DemoCall[];
  emit(event: BackendEvent): void;
}

declare global {
  interface Window {
    __quickbarDemo?: DemoControl;
    __TAURI_INTERNALS__?: unknown;
  }
}

/** A backend with fixed sample data, controllable through `window.__quickbarDemo`. */
export function createDemoBackend(now: () => number = Date.now): Backend {
  const calls: DemoCall[] = [];
  const handlers: { event: BackendEvent; handler: () => void }[] = [];
  let recent: string[] = [];
  let clips = [...DEMO_CLIPS];
  let pending: { id: string; at: number } | null = null;
  let lastQuery = "";
  window.__quickbarDemo = {
    calls,
    emit: (event) => handlers.filter((h) => h.event === event).forEach((h) => h.handler()),
  };
  return {
    async search(query) {
      calls.push({ method: "search", args: [query] });
      const words = fold(query).split(/\s+/).filter(Boolean);
      // Like the engine, a confirm holds only while the same query is shown.
      if (words.join(" ") !== lastQuery) pending = null;
      lastQuery = words.join(" ");
      if (!words.length) {
        return recent.map((id) => ALL_ENTRIES.find((e) => e.item.id === id)!.item);
      }
      const web = webSearch(query.trim());
      const filter = clipFilter(words.join(" "));
      if (filter !== null) {
        const texts = clips.filter((e) => filter.split(" ").every((w) => fold(e.item.title).includes(w)));
        return [...texts.map((e) => e.item), web];
      }
      const found = DEMO_ENTRIES.filter((e) => words.every((w) => fold(e.item.title).includes(w))).map((e) => e.item);
      const clear = fold(DEMO_CLEAR.item.title).startsWith(words.join(" ")) ? [DEMO_CLEAR.item] : [];
      return [...found, ...clear, web];
    },
    async execute(id, alt) {
      calls.push({ method: "execute", args: [id, alt] });
      const waiting = pending;
      pending = null;
      if (id === WEB_SEARCH_ID) return { status: "done", message: null, keepOpen: false };
      const found = ALL_ENTRIES.find((e) => e.item.id === id);
      if (!found) return { status: "error", message: "That result is gone. Search again.", keepOpen: true };
      if (found.error) return { status: "error", message: found.error, keepOpen: true };
      if (found.confirm && !(waiting?.id === id && now() - waiting.at <= 5_000)) {
        pending = { id, at: now() };
        return { status: "confirm", message: found.confirm, keepOpen: true };
      }
      if (found === DEMO_CLEAR) clips = [];
      // A copied text is not learned, as in the core.
      if (!DEMO_CLIPS.includes(found)) recent = [id, ...recent.filter((r) => r !== id)];
      return { status: "done", message: null, keepOpen: false };
    },
    async hide() {
      calls.push({ method: "hide", args: [] });
    },
    async resize(height) {
      calls.push({ method: "resize", args: [height] });
    },
    on(event, handler) {
      handlers.push({ event, handler });
    },
  };
}

/** The Tauri backend inside the app, the demo backend in a plain browser. */
export function chooseBackend(): Backend {
  return "__TAURI_INTERNALS__" in window ? tauriBackend : createDemoBackend();
}
