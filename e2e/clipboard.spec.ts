import { expect, test, type Page } from "@playwright/test";

// J6 against the demo backend: "clip" lists the sample clipboard items.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("typing clip shows the sample items with the clipboard glyph and the length subtitle", async ({ page }) => {
  const search = await open(page);
  await search.fill("clip");
  const options = page.getByRole("option");
  // The three samples, then the web search every query ends with.
  await expect(options).toHaveCount(4);
  await expect(options.nth(0)).toContainText("Invoice 2024-118 total 1250 EUR");
  await expect(options.nth(0)).toContainText("31 characters · copied 2 min ago");
  await expect(options.nth(2)).toContainText("copied 3 d ago");
  for (let i = 0; i < 3; i++) {
    await expect(options.nth(i).locator(".glyph")).toHaveText("C");
    await expect(options.nth(i).locator(".subtitle")).toHaveText(/^\d+ characters · copied /);
  }
});

test("a word after clip filters the items, and other queries do not list them", async ({ page }) => {
  const search = await open(page);
  await search.fill("clip inv");
  await expect(page.getByRole("option")).toHaveCount(2);
  await expect(page.getByRole("option", { name: /Invoice 2024-118/ })).toBeVisible();
  await search.fill("clips");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.getByRole("option").first()).toContainText("Search Google for");
});

test("Enter on a clipboard item executes it and hides the bar", async ({ page }) => {
  const search = await open(page);
  await search.fill("clip");
  await page.getByRole("option").nth(1).hover();
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["clip:ssh", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

test("Clear clipboard history empties the sample items", async ({ page }) => {
  const search = await open(page);
  await search.fill("clear clipboard");
  await expect(page.getByRole("option")).toHaveCount(2);
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["cmd:clear-clipboard", false]]);
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await search.fill("clip");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.getByRole("option").first()).toContainText("Search Google for");
});
