import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// QB-19 journey J10 against the demo backend: an open window is a result,
// listed above the app of the same name; Enter switches to it and hides the
// bar; a window that closed after the bar opened says so and the bar stays.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("J10: excel lists the Excel window first and the app below it, and Enter switches and hides", async ({ page }) => {
  const search = await open(page);
  await search.pressSequentially("excel");
  const options = page.getByRole("option");
  await expect(options).toHaveCount(3);
  const windowRow = options.first();
  await expect(windowRow.locator(".title")).toHaveText("Book1 - Excel");
  await expect(windowRow.locator(".subtitle")).toHaveText("Window · EXCEL.EXE");
  // QB-20: the Excel window shows Excel's icon in the glyph's place.
  await expect(windowRow.locator("img.icon")).toBeVisible();
  await expect(windowRow.locator(".glyph")).toHaveCount(0);
  await expect(windowRow).toHaveAttribute("aria-selected", "true");
  const appRow = options.nth(1);
  await expect(appRow.locator(".title")).toHaveText("Excel");
  await expect(appRow.locator(".subtitle")).toHaveText("Application");

  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["win:1a2b", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
  // A window is never a recent item: the next empty bar lists the sample copies and no window row.
  await page.evaluate(() => window.__quickbarDemo!.emit("shown"));
  await expect(search).toHaveValue("");
  await expect(options.first()).toHaveText(/Invoice 2024-118/);
  await expect(options).toHaveCount(3);
  await expect(options.filter({ hasText: "Book1 - Excel" })).toHaveCount(0);
  await expect(options.locator(".glyph").filter({ hasText: /^T$/ })).toHaveCount(0);
});

test("J10 unhappy path: a window that closed says so in the footer and the bar stays", async ({ page }) => {
  const search = await open(page);
  await search.fill("paint");
  await expect(page.getByRole("option").first()).toContainText("Untitled - Paint");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("That window is closed. Search again.");
  expect(await calls(page, "execute")).toEqual([["win:5e6f", false]]);
  expect(await calls(page, "hide")).toEqual([]);
  await expect(search).toBeFocused();
  await expect(search).toHaveValue("paint");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`axe finds no serious or critical issue with window rows in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await open(page);
    const serious = async () => {
      const { violations } = await new AxeBuilder({ page }).analyze();
      return violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => v.id);
    };
    await search.fill("excel");
    await expect(page.getByRole("option")).toHaveCount(3);
    expect(await serious()).toEqual([]);
    await search.fill("paint");
    await search.press("Enter");
    await expect(page.locator("footer")).toHaveText("That window is closed. Search again.");
    expect(await serious()).toEqual([]);
  });
}
