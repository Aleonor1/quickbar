import { expect, test } from "@playwright/test";

const panelAlpha = (page: import("@playwright/test").Page) =>
  page.locator(".panel").evaluate((panel) => {
    const match = getComputedStyle(panel).backgroundColor.match(/[\d.]+/g) ?? [];
    return match.length > 3 ? Number(match[3]) : 1;
  });

test("the panel is opaque until the shell reports window effects", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".panel")).toBeVisible();
  expect(await panelAlpha(page)).toBe(1);
});

test("the panel turns translucent when the shell sets data-effects", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => document.documentElement.setAttribute("data-effects", "on"));
  expect(await panelAlpha(page)).toBeLessThan(1);
  expect(await panelAlpha(page)).toBeGreaterThan(0.5);
});
