import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// The plain browser runs the UI against the demo backend, which records every
// call in window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

const lastHeight = async (page: Page) => (await calls(page, "resize")).at(-1)?.[0];

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

async function expectNoSeriousA11yIssues(page: Page) {
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id)).toEqual([]);
}

test("a plain browser gets the demo backend, whose empty bar lists the sample copies", async ({ page }) => {
  await open(page);
  expect(await page.evaluate(() => typeof window.__quickbarDemo)).toBe("object");
  // QB-18: the empty bar lists the newest copies, so the demo never shows the
  // empty-query hint (the unit tests cover it).
  await expect(page.getByRole("option")).toHaveCount(3);
  await expect(page.getByRole("option").first()).toHaveText(/Invoice 2024-118 total 1250 EUR/);
  await expect(page.locator("footer")).toHaveText("Enter open · Shift+Enter alternate · Esc close");
});

test("typing quit lists Quit quickbar and Enter runs it", async ({ page }) => {
  const search = await open(page);
  await search.fill("quit");
  await expect(page.getByRole("option")).toHaveCount(2);
  await expect(page.getByRole("option", { name: /Quit quickbar/ })).toHaveAttribute("aria-selected", "true");
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["cmd:quit", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

test("arrows move and wrap the selection, Shift+Enter runs the alternate, hover selects, click runs", async ({ page }) => {
  const search = await open(page);
  await search.fill("quickbar");
  const options = page.getByRole("option");
  await expect(options).toHaveCount(4);
  await search.press("ArrowDown");
  await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(search).toHaveAttribute("aria-activedescendant", (await options.nth(1).getAttribute("id"))!);
  await search.press("ArrowDown");
  await search.press("ArrowDown");
  await search.press("ArrowDown");
  await expect(options.nth(0)).toHaveAttribute("aria-selected", "true");
  await search.press("ArrowUp");
  await expect(options.nth(3)).toHaveAttribute("aria-selected", "true");

  await search.fill("raport");
  await search.press("Shift+Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["file:raport", true]]);

  // The run hid the window; a click works again once it is shown.
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await search.fill("quickbar");
  await options.nth(2).hover();
  await expect(options.nth(2)).toHaveAttribute("aria-selected", "true");
  await options.nth(1).click();
  await expect(search).toBeFocused();
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["file:raport", true],
    ["cmd:settings", false],
  ]);
});

test("Esc clears the query first and hides on an empty query", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Escape");
  await expect(search).toHaveValue("");
  await expect(page.getByRole("option", { name: /Invoice 2024-118/ })).toBeVisible();
  expect(await calls(page, "hide")).toEqual([]);
  await search.press("Escape");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

test("showing the window clears, focuses, and lists recent items", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Enter");
  await search.fill("leftover");
  await search.blur();
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(search).toHaveValue("");
  await expect(search).toBeFocused();
  await expect(page.getByRole("option", { name: /Google Chrome/ })).toBeVisible();
});

test("only the web fallback, confirm, and error states show in the list and the footer", async ({ page }) => {
  await page.clock.install();
  const search = await open(page);
  await search.fill("zzz");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.getByRole("option", { name: /Search Google for "zzz"/ })).toBeVisible();

  await search.fill("restart");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "hide")).toEqual([]);
  await expectNoSeriousA11yIssues(page);
  // Past the pause that keeps a double tap from confirming.
  await page.clock.fastForward(700);
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);

  // The run hid the window; Enter works again once it is shown.
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await search.fill("broken");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("Could not open Broken shortcut");
  expect(await calls(page, "hide")).toHaveLength(1);
});

test("the window height follows the rows, at most 8, and the list scrolls", async ({ page }) => {
  const search = await open(page);
  // Panel chrome 18 + input 56 + the three sample copies + footer 28.
  await expect.poll(() => lastHeight(page)).toBe(18 + 56 + 3 * 48 + 28);
  await search.fill("quickbar");
  await expect.poll(() => lastHeight(page)).toBe(18 + 56 + 4 * 48 + 28);
  await search.fill("o");
  await expect(page.getByRole("option")).toHaveCount(11);
  await expect.poll(() => lastHeight(page)).toBe(18 + 56 + 8 * 48 + 28);
  const list = page.getByRole("listbox", { name: "Results" });
  expect(await list.evaluate((el) => el.clientHeight)).toBe(8 * 48);
  await search.press("ArrowUp");
  await expect(page.getByRole("option").nth(10)).toBeInViewport();
  expect(await list.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
});

test("J4: any text ends with a web search for the text as typed, and Enter on it runs at once", async ({ page }) => {
  const search = await open(page);
  await search.fill("ce mai faci & 100%");
  const options = page.getByRole("option");
  await expect(options.last()).toHaveText(/Search Google for "ce mai faci & 100%"/);
  await expect(options.last()).toHaveText(/www\.google\.com/);
  await search.fill("restart");
  await expect(options).toHaveCount(2);
  await expect(options.first()).toHaveText(/Restart/);
  await expect(options.last()).toHaveText(/Search Google for "restart"/);
  await search.fill("Zzz Întrebare");
  await expect(options).toHaveCount(1);
  await expect(options.first()).toHaveAttribute("aria-selected", "true");
  await expect(options.first()).toHaveText(/Search Google for "Zzz Întrebare"/);
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["web:search", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  // The web search is not learned: the empty bar lists the copies only.
  await search.fill("");
  await expect(options).toHaveCount(3);
  await expect(page.getByRole("option", { name: /Search Google/ })).toHaveCount(0);
});

test("J5: Enter on Restart asks in the footer and keeps the bar open, a second Enter runs it", async ({ page }) => {
  await page.clock.install();
  const search = await open(page);
  await search.fill("restart");
  await expect(page.getByRole("option", { name: /Restart/ })).toHaveAttribute("aria-selected", "true");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "hide")).toEqual([]);
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);
  await page.clock.fastForward(700);
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([
    ["sys:restart", false],
    ["sys:restart", false],
  ]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`axe finds no serious or critical issue in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await open(page);
    await expectNoSeriousA11yIssues(page);
    await search.fill("o");
    await expect(page.getByRole("option")).toHaveCount(11);
    await expectNoSeriousA11yIssues(page);
    await search.fill("zzz");
    await expect(page.getByRole("option", { name: /Search Google for "zzz"/ })).toBeVisible();
    await expectNoSeriousA11yIssues(page);
  });
}

test("a double or held Enter on a confirm item asks once and runs nothing", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await expect(page.getByRole("option")).toHaveCount(2);
  // Two presses in one task: the second arrives while the first is in flight.
  await search.evaluate((input) => {
    for (let i = 0; i < 2; i++) {
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    }
  });
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);

  await search.fill("restartx");
  await search.fill("restart");
  await page.keyboard.down("Enter");
  await expect.poll(() => calls(page, "execute")).toHaveLength(2);
  // Still held: the browser repeats the keydown.
  await page.keyboard.down("Enter");
  await page.keyboard.up("Enter");
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toHaveLength(2);
  expect(await calls(page, "hide")).toEqual([]);
});

test("a double click on a confirm row asks once and runs nothing", async ({ page }) => {
  await page.clock.install();
  const search = await open(page);
  await search.fill("restart");
  const restart = page.getByRole("option", { name: /Restart/ });
  await restart.dblclick();
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);
  expect(await calls(page, "hide")).toEqual([]);
  // Past the pause, a click confirms and runs it.
  await page.clock.fastForward(700);
  await restart.click();
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  expect(await calls(page, "execute")).toHaveLength(2);
});
