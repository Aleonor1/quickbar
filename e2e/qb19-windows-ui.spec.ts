import { expect, test, type Page } from "@playwright/test";

// QB-19 UI charters the tester walked that qb19-windows.spec.ts does not cover:
// typing clears the closed-window message and keeps the bar open; a window found
// by its program name runs with the keyboard and hides the bar.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

async function open(page: Page) {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  return search;
}

test("a closed window's message clears as soon as the user types, and the bar stays open", async ({ page }) => {
  const search = await open(page);
  await search.fill("paint");
  await expect(page.getByRole("option").first()).toContainText("Untitled - Paint");
  await search.press("Enter");
  await expect(page.locator("footer")).toHaveText("That window is closed. Search again.");
  await search.press("x");
  await expect(page.locator("footer")).toContainText("Enter open");
  await expect(page.locator("footer")).not.toContainText("closed");
  expect(await calls(page, "hide")).toEqual([]);
  await expect(search).toHaveValue("paintx");
});

test("pull finds the Chrome window, and Enter on it switches and hides the bar", async ({ page }) => {
  const search = await open(page);
  await search.pressSequentially("pull");
  const options = page.getByRole("option");
  await expect(options.first().locator(".title")).toHaveText("Pull requests · GitHub");
  await expect(options.first().locator(".subtitle")).toHaveText("Window · chrome.exe");
  // QB-20: the Chrome window shows the icon of its program.
  await expect(options.first().locator("img.icon")).toBeVisible();
  await search.press("ArrowDown");
  await search.press("ArrowUp");
  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["win:3c4d", false]]);
  await expect.poll(() => calls(page, "hide")).toHaveLength(1);
});
