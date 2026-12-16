// The one module the UI talks to the backend through. In the Tauri app it
// calls the Rust commands; in a plain browser it uses a demo backend.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Kind = "app" | "file" | "folder" | "calculator" | "web" | "system" | "clipboard" | "command" | "window";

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
  /** A done message for the footer; the bar stays open. */
  message?: string;
}

function entry(id: string, kind: Kind, title: string, subtitle: string, more: Partial<DemoEntry> = {}): DemoEntry {
  return { item: { id, title, subtitle, kind, icon: null }, ...more };
}

/** A small SVG icon as a data URL; the real backend sends PNG data URLs. */
const svgIcon = (body: string) =>
  "data:image/svg+xml," +
  encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">${body}</svg>`);

const CODE_ICON = svgIcon(
  '<rect width="24" height="24" rx="5" fill="#1f6fb2"/>' +
    '<path d="M9 7l-5 5 5 5M15 7l5 5-5 5" fill="none" stroke="#fff" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
);
const CHROME_ICON = svgIcon(
  '<path d="M12 12V1a11 11 0 0 1 9.53 16.5z" fill="#db4437"/>' +
    '<path d="M12 12l9.53 5.5a11 11 0 0 1-19.06 0z" fill="#0f9d58"/>' +
    '<path d="M12 12L2.47 17.5A11 11 0 0 1 12 1z" fill="#f4b400"/>' +
    '<circle cx="12" cy="12" r="5.5" fill="#fff"/><circle cx="12" cy="12" r="4.2" fill="#4285f4"/>',
);

const EXCEL_ICON = svgIcon(
  '<rect width="24" height="24" rx="4" fill="#1d6f42"/>' +
    '<path d="M7 7l10 10M17 7L7 17" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round"/>',
);

/** An app with its own icon; any other entry shows the glyph of its kind. */
function app(id: string, title: string, icon: string): DemoEntry {
  const sample = entry(id, "app", title, "Application");
  return { ...sample, item: { ...sample.item, icon } };
}

/** A window whose program has an icon. */
function windowWithIcon(id: string, title: string, subtitle: string, icon: string): DemoEntry {
  const sample = entry(id, "window", title, subtitle);
  return { ...sample, item: { ...sample.item, icon } };
}

export const DEMO_ENTRIES: DemoEntry[] = [
  app("app:code", "Visual Studio Code", CODE_ICON),
  app("app:chrome", "Google Chrome", CHROME_ICON),
  entry("app:broken", "app", "Broken shortcut", "Application", { error: "Could not open Broken shortcut" }),
  // QB-19: open windows come before the app of the same name, as the core's boost ranks them. This
  // backend matches titles only; the core also matches the program name (chrome for chrome.exe).
  // QB-20: a window shows its program's icon (Chrome's is the app's); Paint's program has none, so it keeps the glyph.
  windowWithIcon("win:1a2b", "Book1 - Excel", "Window · EXCEL.EXE", EXCEL_ICON),
  windowWithIcon("win:3c4d", "Pull requests · GitHub", "Window · chrome.exe", CHROME_ICON),
  entry("win:5e6f", "window", "Untitled - Paint", "Window · mspaint.exe", { error: "That window is closed. Search again." }),
  entry("app:excel", "app", "Excel", "Application"),
  entry("file:raport", "file", "Raport Școală.docx", "~/Documents", { alt: "Reveal in File Explorer" }),
  // QB-21: a file of the own index and one Everything found elsewhere on the PC.
  entry("file:buget-2025", "file", "Buget 2025.xlsx", "~/Documents", { alt: "Reveal in File Explorer" }),
  entry("file:buget-2026", "file", "buget-2026.xlsx", "D:\\Proiecte", { alt: "Reveal in File Explorer" }),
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

/** Clipboard history samples, newest first; a "clip" query lists them, and the empty bar the newest 10, as in the core. */
export const DEMO_CLIPS: DemoEntry[] = [
  clip("clip:invoice", "Invoice 2024-118 total 1250 EUR", "2 min ago"),
  clip("clip:ssh", "ssh deploy@build.example.com", "1 h ago"),
  clip("clip:address", "Strada Școlii 12, Cluj-Napoca", "3 d ago"),
];

/** The clear command: listed for "clear clipboard" queries only, so other queries keep their results. */
export const DEMO_CLEAR: DemoEntry = entry("cmd:clear-clipboard", "command", "Clear clipboard history", "quickbar command");

/** The update check: listed for queries whose first word is "update", "updates" or "check", so other queries keep their results. */
export const DEMO_UPDATE: DemoEntry = entry("cmd:update", "command", "Check for quickbar updates", "quickbar 0.3.0", {
  message: "quickbar 0.3.0 is up to date.",
});

const ALL_ENTRIES = [...DEMO_ENTRIES, ...DEMO_CLIPS, DEMO_CLEAR, DEMO_UPDATE];

const WEB_SEARCH_ID = "web:search";

/** How many copies the demo's empty bar lists: the core's default `clipboardOnEmptyBar`. */
const EMPTY_BAR_CLIPS = 10;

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
export function createDemoBackend(now: () => number = Date.now, copies: DemoEntry[] = DEMO_CLIPS): Backend {
  const calls: DemoCall[] = [];
  const handlers: { event: BackendEvent; handler: () => void }[] = [];
  let recent: string[] = [];
  let clips = [...copies];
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
        // The empty bar: the newest copies, then the recent entries (a copy is never one).
        const copies = clips.slice(0, EMPTY_BAR_CLIPS).map((e) => e.item);
        return [...copies, ...recent.map((id) => ALL_ENTRIES.find((e) => e.item.id === id)!.item)];
      }
      const web = webSearch(query.trim());
      const filter = clipFilter(words.join(" "));
      if (filter !== null) {
        const texts = clips.filter((e) => filter.split(" ").every((w) => fold(e.item.title).includes(w)));
        return [...texts.map((e) => e.item), web];
      }
      const found = DEMO_ENTRIES.filter((e) => words.every((w) => fold(e.item.title).includes(w))).map((e) => e.item);
      const clear = fold(DEMO_CLEAR.item.title).startsWith(words.join(" ")) ? [DEMO_CLEAR.item] : [];
      const update = /^(update|updates|check)$/.test(words[0]) ? [DEMO_UPDATE.item] : [];
      return [...found, ...clear, ...update, web];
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
      // A copied text and a window are not learned, as in the core.
      if (!DEMO_CLIPS.includes(found) && found.item.kind !== "window") recent = [id, ...recent.filter((r) => r !== id)];
      if (found.message) return { status: "done", message: found.message, keepOpen: true };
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
  if ("__TAURI_INTERNALS__" in window) return tauriBackend;
  // A demo hook for the empty-query hint: `?clips=none` starts the demo with no copies (QB-23).
  const noCopies = new URLSearchParams(window.location.search).get("clips") === "none";
  return createDemoBackend(Date.now, noCopies ? [] : DEMO_CLIPS);
}
