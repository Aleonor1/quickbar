import { expect, test, type Page } from "@playwright/test";

// QB-1 round 2 (head 4b99a62): keyboard journeys after the round-1 fixes.
// The plain browser runs the demo backend, which records every call in
// window.__quickbarDemo.calls.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("two separate Enter presses on a normal row run it once", async ({ page }) => {
  const search = await open(page);
  await search.fill("chrome");
  await search.press("Enter");
  await search.press("Enter");
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  await page.waitForTimeout(300);
  expect(await calls(page, "execute")).toEqual([["app:chrome", false]]);
});

test("two separate Enter presses on a confirm item ask once and run nothing", async ({ page }) => {
  const search = await open(page);
  await search.fill("restart");
  await search.press("Enter");
  await search.press("Enter");
  await page.waitForTimeout(300);
  expect(await calls(page, "execute")).toEqual([["sys:restart", false]]);
  expect(await calls(page, "hide")).toEqual([]);
  await expect(page.locator("footer")).toHaveText("Press Enter again to restart");
});

test("typing after a confirm drops the armed confirm", async ({ page }) => {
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
  await expect(page.locator("footer")).toHaveText("Enter open · Shift+Enter alternate · Esc close");
  expect(await calls(page, "hide")).toEqual([]);
});

test("arrows wrap through three rows", async ({ page }) => {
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
