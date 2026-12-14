import { mountApp } from "./app";
import { chooseBackend } from "./ipc";

const root = document.getElementById("app");
if (root) mountApp(root, chooseBackend());
