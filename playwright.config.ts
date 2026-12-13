import { defineConfig, devices } from "@playwright/test";

// The UI runs in a plain browser against the Vite dev server. Without Tauri the
// UI falls back to its built-in demo backend (window.__quickbarDemo).
export default defineConfig({
  testDir: "e2e",
  timeout: 15_000,
  retries: 0,
  reporter: [["list"], ["html", { open: "never", outputFolder: "playwright-report" }]],
  use: {
    baseURL: "http://localhost:1420",
    trace: "off",
    screenshot: "only-on-failure",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 720, height: 480 } } }],
  webServer: {
    command: "npx vite --port 1420 --strictPort",
    url: "http://localhost:1420",
    reuseExistingServer: false,
    // Wait for Vite to exit so a run straight after this one passes Vite's command lock.
    gracefulShutdown: { signal: "SIGTERM", timeout: 10_000 },
    timeout: 60_000,
  },
});
