/** Renders the launcher shell into `root`. */
export function mountApp(root: HTMLElement): void {
  root.innerHTML = "";
  const input = document.createElement("input");
  input.type = "search";
  input.placeholder = "Search apps, files, commands";
  input.setAttribute("aria-label", "Search");
  input.autocomplete = "off";
  input.spellcheck = false;
  root.append(input);
  input.focus();
}
