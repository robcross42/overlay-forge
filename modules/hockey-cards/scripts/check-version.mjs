import { readFileSync } from "node:fs";
import assert from "node:assert/strict";
const read = (path) =>
  readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const version = JSON.parse(read("package.json")).version;
assert.match(version, /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/);
const lock = JSON.parse(read("package-lock.json"));
for (const mirror of [
  lock.version,
  lock.packages[""].version,
  JSON.parse(read("src-tauri/tauri.conf.json")).version,
  read("src-tauri/Cargo.toml").match(/^version = "([^"]+)"/m)?.[1],
  read("src-tauri/Cargo.lock")
    .replaceAll("\r", "")
    .match(/name = "hockey-card-companion"\nversion = "([^"]+)"/)?.[1],
])
  assert.equal(mirror, version, "Version metadata drift");
if (process.env.GITHUB_REF_TYPE === "tag") {
  assert.equal(process.env.GITHUB_REF_NAME, `v${version}`);
  assert.ok(read("CHANGELOG.md").includes(`## [${version}]`));
  assert.ok(read(`docs/releases/v${version}.md`).trim());
}
console.log(`Version metadata synchronized: ${version}`);
