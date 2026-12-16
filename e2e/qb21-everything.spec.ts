import { expect, test, type Page } from "@playwright/test";

// QB-21, journey J11: a file Everything found outside Desktop, Documents and Downloads
// is listed with its folder among the own index's files, opens with Enter and is shown
// in File Explorer with Shift+Enter. The demo backend lists both kinds of file at once;
// in the app Everything's rows arrive a moment later through index-updated.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("J11: a query lists the own index's file and the whole-disk file, each with its folder", async ({ page }) => {
  const search = await open(page);
  await search.fill("buget");
  const files = page.getByRole("option").filter({ hasText: ".xlsx" });
  await expect(files).toHaveCount(2);
  await expect(files.locator(".title")).toHaveText(["Buget 2025.xlsx", "buget-2026.xlsx"]);
  await expect(files.locator(".subtitle")).toHaveText(["~/Documents", "D:\\Proiecte"]);
  await expect(files.locator(".glyph")).toHaveText(["F", "F"]);
});

test("J11: Enter opens the whole-disk file and hides the bar", async ({ page }) => {
  const search = await open(page);
  await search.fill("buget-2026");
  await expect(page.getByRole("option").first().locator(".title")).toHaveText("buget-2026.xlsx");
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["file:buget-2026", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});

test("J11: Shift+Enter shows the whole-disk file in File Explorer", async ({ page }) => {
  const search = await open(page);
  await search.fill("buget 2026");
  await expect(page.getByRole("option").first().locator(".title")).toHaveText("buget-2026.xlsx");
  await search.press("Shift+Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["file:buget-2026", true]]);
});
