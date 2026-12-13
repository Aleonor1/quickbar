import { expect, test } from "@playwright/test";

test("the launcher opens with a focused search box", async ({ page }) => {
  await page.goto("/");
  const search = page.getByRole("combobox", { name: "Search" });
  await expect(search).toBeVisible();
  await expect(search).toBeFocused();
});
