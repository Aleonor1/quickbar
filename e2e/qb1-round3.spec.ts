import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// QB-1 round 3 (head 0533d72): activation pauses after a confirm and after a
// hidden run, and a fresh show at row 0. Time is controlled with page.clock so
// the 600 ms pause and the 5 s confirm window are exact.
// The plain browser runs the demo backend, which records every call in
// window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

const FOOTER_KEYS = "Enter open · Shift+Enter alternate · Esc close";

async function open(page: Page) {
  await page.clock.install();
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("a double click on a confirm row asks once and runs nothing", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  const row = page.getByRole("option", { name: /Restart/ });
  await row.click();
  await row.click();
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);
  expect(await calls(page, "hide")).toEqual([]);
});

test("a click after the 600 ms pause confirms, and the next press within 5 s runs", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  const row = page.getByRole("option", { name: /Restart/ });
  await row.click();
  await page.clock.runFor(700);
  await row.click();
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  expect(await calls(page, "execute")).toEqual([
    ["sys:restart", false],
    ["sys:restart", false],
  ]);
});

test("two Enter presses in quick succession on a confirm item ask once", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await search.press("Enter");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);
  expect(await calls(page, "hide")).toEqual([]);
});

test("two separate Enter presses on a normal row run it once", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Enter");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  expect(await calls(page, "execute")).toEqual([["app:chrome", false]]);
});

test("after a run hides the window, Enter waits for the next show, then runs row 0", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await search.press("Enter");
  expect(await calls(page, "execute")).toEqual([["app:chrome", false]]);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(search).toBeFocused();
  await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await search.press("Enter");
  // Row 0 of the empty bar is the newest copy (QB-18).
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["app:chrome", false],
    ["clip:invoice", false],
  ]);
});

test("a fresh show starts at row 0 even when the empty query is unchanged", async ({ page }) => {
  const search = await open(page);
  await search.fill("code");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await search.fill("chrome");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(2);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(page.getByRole("option").nth(1)).toBeVisible();
  await search.press("ArrowDown");
  await expect(page.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
});

test("typing after a confirm drops the pause and the armed confirm", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await search.press("Enter");
  await search.press("x");
  await search.press("Backspace");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toEqual([
    ["sys:restart", false],
    ["sys:restart", false],
  ]);
  expect(await calls(page, "hide")).toEqual([]);
});

test("Escape after a confirm clears the message and the query", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await search.press("Enter");
  await search.press("Escape");
  await expect(search).toHaveValue("");
  await expect(page.locator("footer")).toHaveText(FOOTER_KEYS);
  expect(await calls(page, "hide")).toEqual([]);
});

test("arrows wrap through four rows", async ({ page }) => {
  const search = await open(page);
  await search.fill("quickbar");
  const options = page.getByRole("option");
  await expect(options).toHaveCount(4);
  await search.press("ArrowDown");
  await search.press("ArrowUp");
  await search.press("ArrowUp");
  await expect(options.nth(3)).toHaveAttribute("aria-selected", "true");
  await expect(search).toHaveAttribute("aria-activedescendant", (await options.nth(3).getAttribute("id"))!);
});

test("an index update keeps the selected row, a new query selects the first", async ({ page }) => {
  const search = await open(page);
  await search.fill("quickbar");
  await search.press("ArrowDown");
  const second = page.getByRole("option").nth(1);
  await expect(second).toHaveAttribute("aria-selected", "true");
  await page.evaluate(() => window.__quickbarDemo!.emit("index-updated"));
  await expect(second).toHaveAttribute("aria-selected", "true");
  await search.fill("quick");
  await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
});

test("axe finds no serious or critical issue on the confirm and no-results screens", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await search.press("Enter");
  const confirm = await new AxeBuilder({ page }).analyze();
  expect(confirm.violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
  await search.fill("zzz");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.getByRole("option", { name: /Search Google for "zzz"/ })).toBeVisible();
  const none = await new AxeBuilder({ page }).analyze();
  expect(none.violations.filter((v) => v.impact === "serious" || v.impact === "critical")).toEqual([]);
});

test("Escape hides, a new show, then Enter runs row 0", async ({ page }) => {
  const search = await open(page);
  await search.fill("code");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await search.press("Escape");
  await expect.poll(() => calls(page, "hide")).toHaveLength(2);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  // Row 0 of the empty bar is the newest copy (QB-18).
  await expect(page.getByRole("option").first()).toHaveText(/Invoice 2024-118/);
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["app:code", false],
    ["clip:invoice", false],
  ]);
});
