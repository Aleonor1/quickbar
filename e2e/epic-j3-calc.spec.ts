import { expect, test, type Page } from "@playwright/test";

// EPIC-1 journey J3: the calculator row is first for a query the backend answers,
// Enter runs it. The demo backend lists a fixed "= 87" row for "87"; it does not
// evaluate expressions (the core tests do), so the row is reached with that query.

const calls = (page: Page, method: string) =>
  page.evaluate((m) => window.__quickbarDemo!.calls.filter((c) => c.method === m).map((c) => c.args), method);

test("J3: the calculator row comes first with the copy hint and Enter runs it", async ({ page }) => {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeFocused();
  await search.pressSequentially("87");
  const first = page.getByRole("option").first();
  await expect(first).toContainText("= 87");
  await expect(first).toContainText("Calculator · Enter to copy");
  await expect(first).toHaveAttribute("aria-selected", "true");

  await search.press("Enter");
  await expect.poll(() => calls(page, "execute")).toEqual([["calc", false]]);
});
