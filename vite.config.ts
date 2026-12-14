import { defineConfig } from "vitest/config";

// Tauri serves the built UI from dist/; the dev server port is fixed so the
// Tauri dev shell and Playwright both know where to find it.
export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "../dist", emptyOutDir: true, target: "es2022" },
  test: {
    root: ".",
    include: ["ui/src/**/*.test.ts", "scripts/**/*.test.mjs"],
    environment: "jsdom",
    coverage: {
      provider: "v8",
      include: ["ui/src/**/*.ts"],
      exclude: ["ui/src/**/*.test.ts", "ui/src/main.ts"],
      reporter: ["text-summary", "lcov"],
      reportsDirectory: "coverage/ui",
    },
  },
});
