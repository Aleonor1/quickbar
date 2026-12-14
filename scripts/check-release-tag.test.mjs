// @vitest-environment node
import { describe, expect, it } from "vitest";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { checkReleaseTag } from "./check-release-tag.mjs";

const script = fileURLToPath(new URL("./check-release-tag.mjs", import.meta.url));

function config(version) {
  const dir = mkdtempSync(join(tmpdir(), "qb-tag-"));
  const path = join(dir, "tauri.conf.json");
  writeFileSync(path, JSON.stringify({ productName: "quickbar", version }));
  return path;
}

function run(...args) {
  return spawnSync(process.execPath, [script, ...args], { encoding: "utf8" });
}

describe("checkReleaseTag", () => {
  it("accepts a tag that is v plus the version", () => {
    expect(checkReleaseTag("v0.1.0", "0.1.0")).toEqual({ ok: true, version: "0.1.0" });
  });

  it("accepts a refs/tags/ prefixed ref", () => {
    expect(checkReleaseTag("refs/tags/v1.2.3", "1.2.3").ok).toBe(true);
  });

  it("rejects a tag whose version differs from the configured one", () => {
    const result = checkReleaseTag("v0.1.1", "0.1.0");
    expect(result.ok).toBe(false);
    expect(result.message).toContain("v0.1.1");
    expect(result.message).toContain("0.1.0");
  });

  it("rejects a tag without the v prefix", () => {
    expect(checkReleaseTag("0.1.0", "0.1.0").ok).toBe(false);
  });

  it("rejects an empty tag", () => {
    expect(checkReleaseTag("", "0.1.0").ok).toBe(false);
  });

  it("rejects a missing version", () => {
    expect(checkReleaseTag("v0.1.0", undefined).ok).toBe(false);
  });
});

describe("check-release-tag command", () => {
  it("exits 0 when the tag matches the version in the config", () => {
    const result = run("v0.1.0", config("0.1.0"));
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("0.1.0");
  });

  it("exits 1 and says why when the tag is v0.1.1 and the version is 0.1.0", () => {
    const result = run("v0.1.1", config("0.1.0"));
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("does not match");
  });

  it("exits 2 without a tag argument", () => {
    expect(run().status).toBe(2);
  });

  it("exits 1 when the config file cannot be read", () => {
    const result = run("v0.1.0", join(tmpdir(), "qb-missing", "tauri.conf.json"));
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("cannot read");
  });

  it("reads src-tauri/tauri.conf.json by default and matches the committed version", () => {
    const committed = JSON.parse(
      readFileSync(fileURLToPath(new URL("../src-tauri/tauri.conf.json", import.meta.url)), "utf8"),
    );
    expect(run(`v${committed.version}`).status).toBe(0);
  });
});
