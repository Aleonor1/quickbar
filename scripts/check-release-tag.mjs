// Release guard: the tag being published must be "v" plus the version in
// src-tauri/tauri.conf.json, so a release never carries a wrong version.
//
//   node scripts/check-release-tag.mjs <tag> [path/to/tauri.conf.json]
//
// Exit 0 when they match, 1 when they do not or the file cannot be read, 2 on
// usage error. <tag> may be a bare tag (v0.1.0) or a ref (refs/tags/v0.1.0).
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const DEFAULT_CONFIG = fileURLToPath(new URL("../src-tauri/tauri.conf.json", import.meta.url));

export function checkReleaseTag(tag, version) {
  const name = String(tag ?? "").replace(/^refs\/tags\//, "");
  if (!version) {
    return { ok: false, message: "tauri.conf.json has no version" };
  }
  if (name !== `v${version}`) {
    return {
      ok: false,
      message: `tag "${name}" does not match tauri.conf.json version ${version} (expected v${version})`,
    };
  }
  return { ok: true, version };
}

function main(argv) {
  const [tag, configPath = DEFAULT_CONFIG] = argv;
  if (!tag) {
    console.error("usage: check-release-tag.mjs <tag> [tauri.conf.json]");
    return 2;
  }
  let version;
  try {
    version = JSON.parse(readFileSync(configPath, "utf8")).version;
  } catch (error) {
    console.error(`cannot read the version from ${configPath}: ${error.message}`);
    return 1;
  }
  const result = checkReleaseTag(tag, version);
  if (!result.ok) {
    console.error(result.message);
    return 1;
  }
  console.log(`tag ${tag} matches version ${result.version}`);
  return 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.exitCode = main(process.argv.slice(2));
}
