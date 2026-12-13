import { describe, expect, it } from "vitest";
import { mountApp } from "./app";

describe("mountApp", () => {
  it("renders a focused search box", () => {
    const root = document.createElement("div");
    document.body.append(root);
    mountApp(root);
    const input = root.querySelector("input");
    expect(input?.getAttribute("aria-label")).toBe("Search");
    expect(document.activeElement).toBe(input);
  });
});
