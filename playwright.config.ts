import { defineConfig, devices } from "@playwright/test";

// The UI runs in a plain browser against the Vite dev server. The Tauri
// backend is replaced by an IPC mock injected per test (e2e/tauri-mock.ts).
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
    timeout: 60_000,
  },
});
