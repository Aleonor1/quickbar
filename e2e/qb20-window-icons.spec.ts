import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// QB-20: window rows show the icon of their program, the same way app rows do.
// The demo backend gives the sample Excel and Chrome windows an icon and leaves
// "Untitled - Paint" without one.

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("a window row shows its program's icon and a window without one shows the T glyph", async ({ page }) => {
  const search = await open(page);
  await search.fill("e");
  const excel = page.getByRole("option", { name: /^Book1 - Excel/ });
  const icon = excel.locator("img.icon");
  await expect(icon).toBeVisible();
  await expect(icon).toHaveAttribute("src", /^data:image\//);
  await expect(icon).toHaveAttribute("aria-hidden", "true");
  // Loaded, and drawn like an app row's icon.
  await expect.poll(() => icon.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  expect(await icon.boundingBox()).toMatchObject({ width: 24, height: 24 });
  await expect(excel.locator(".glyph")).toHaveCount(0);
  await expect(page.getByRole("option", { name: /^Pull requests/ }).locator("img.icon")).toBeVisible();

  const paint = page.getByRole("option", { name: /^Untitled - Paint/ });
  await expect(paint.locator(".glyph")).toHaveText("T");
  await expect(paint.locator("img")).toHaveCount(0);
});

test("the Chrome window and the Chrome app show the same icon", async ({ page }) => {
  const search = await open(page);
  const src = (name: RegExp) => page.getByRole("option", { name }).locator("img.icon").getAttribute("src");
  await search.fill("pull");
  const windowIcon = await src(/^Pull requests/);
  await search.fill("google");
  expect(windowIcon).not.toBeNull();
  expect(await src(/^Google Chrome/)).toBe(windowIcon);
});

test("an icon that fails to load gives the window row its T glyph back", async ({ page }) => {
  const search = await open(page);
  await search.fill("book1");
  const row = page.getByRole("option", { name: /^Book1 - Excel/ });
  await expect(row.locator("img.icon")).toBeVisible();
  await row.locator("img.icon").evaluate((img) => img.dispatchEvent(new Event("error")));
  await expect(row.locator("img")).toHaveCount(0);
  await expect(row.locator(".glyph")).toHaveText("T");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`axe finds no violation with window icons shown in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await open(page);
    await search.fill("e");
    await expect(page.getByRole("option", { name: /^Book1 - Excel/ }).locator("img.icon")).toBeVisible();
    await expect(page.getByRole("option", { name: /^Untitled - Paint/ }).locator(".glyph")).toHaveText("T");
    const { violations } = await new AxeBuilder({ page }).disableRules(["page-has-heading-one"]).analyze();
    expect(violations.map((v) => `${v.id} (${v.impact})`)).toEqual([]);
  });
}
