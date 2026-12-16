import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

// QB-15: the demo backend gives Visual Studio Code and Google Chrome an icon
// and leaves "Broken shortcut" without one.

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("an app row shows its own icon and an app without one shows its glyph", async ({ page }) => {
  const search = await open(page);
  await search.fill("o");
  const code = page.getByRole("option", { name: /^Visual Studio Code/ });
  const icon = code.locator("img.icon");
  await expect(icon).toBeVisible();
  await expect(icon).toHaveAttribute("src", /^data:image\//);
  await expect(icon).toHaveAttribute("alt", "");
  await expect(icon).toHaveAttribute("aria-hidden", "true");
  // Loaded, and drawn at 24x24 CSS pixels in the glyph's place.
  await expect.poll(() => icon.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  expect(await icon.boundingBox()).toMatchObject({ width: 24, height: 24 });
  await expect(code.locator(".glyph")).toHaveCount(0);
  await expect(page.getByRole("option", { name: /^Google Chrome/ }).locator("img.icon")).toBeVisible();

  const broken = page.getByRole("option", { name: /^Broken shortcut/ });
  await expect(broken.locator(".glyph")).toHaveText("A");
  await expect(broken.locator("img")).toHaveCount(0);
  // Other kinds keep their glyphs.
  await search.fill("quit");
  await expect(page.getByRole("option", { name: /Quit quickbar/ }).locator(".glyph")).toHaveText(">");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`axe finds no violation with app icons shown in ${colorScheme} mode`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    const search = await open(page);
    await search.fill("o");
    // The two apps with an icon and, since QB-20, the Excel window ("o" is not in the Chrome window's title).
    await expect(page.locator("img.icon")).toHaveCount(3);
    // Every rule at every impact, except the page-level best practice that
    // the launcher (one search box, no heading) has failed since QB-1.
    const { violations } = await new AxeBuilder({ page }).disableRules(["page-has-heading-one"]).analyze();
    expect(violations.map((v) => `${v.id} (${v.impact})`)).toEqual([]);
  });
}
