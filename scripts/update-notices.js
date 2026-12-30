// Writes `THIRD-PARTY-NOTICES.txt`, the licenses of the packages in the built
// app: `npm run update-notices`. Run it after changing a dependency.

import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const OUTPUT = join(ROOT, "THIRD-PARTY-NOTICES.txt");
const CLIENT_SUPPORT = join(ROOT, "src-tauri/src/app_core/client_support.json");
const TARGETS = ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"];

const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense)/i;
const RULE = "=".repeat(80);

function run(command, args) {
  const options = { cwd: ROOT, encoding: "utf8", maxBuffer: 1024 ** 3 };
  return execFileSync(command, args, options);
}

/** The crates that are compiled into the app, without build and test tools. */
function crates(target) {
  const { packages, resolve } = JSON.parse(
    run("cargo", [
      "metadata",
      "--format-version=1",
      "--locked",
      `--filter-platform=${target}`,
      "--manifest-path=src-tauri/Cargo.toml",
    ]),
  );
  const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
  const used = new Set([resolve.root]);
  // A set also visits what is added to it during the loop.
  for (const id of used) {
    for (const { pkg, dep_kinds } of nodes.get(id).deps) {
      if (dep_kinds.some(({ kind }) => kind === null)) used.add(pkg);
    }
  }
  used.delete(resolve.root);
  return packages
    .filter(({ id }) => used.has(id))
    .map(({ name, version, license, repository, manifest_path }) => ({
      name,
      version,
      license,
      source: repository ?? `https://crates.io/crates/${name}`,
      folder: dirname(manifest_path),
    }));
}

function npmPackages() {
  const list = run("npm", ["ls", "--omit=dev", "--all", "--parseable"]);
  const folders = list.trim().split("\n").slice(1);
  return folders.map((folder) => {
    const json = readFileSync(join(folder, "package.json"), "utf8");
    const { name, version, license } = JSON.parse(json);
    const source = `https://www.npmjs.com/package/${name}`;
    return { name, version, license, source, folder };
  });
}

/** Some packages have a folder of licenses, such as `LICENSES/MIT.txt`. */
function allLicenseFiles(folder) {
  const files = [];
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    if (!LICENSE_FILE.test(entry.name)) continue;
    if (entry.isDirectory()) {
      const inside = readdirSync(join(folder, entry.name));
      files.push(...inside.map((file) => join(entry.name, file)));
    } else {
      files.push(entry.name);
    }
  }
  return files;
}

/** Where a package lets the user choose, this chooses MIT. */
function licenseFiles({ license, folder }) {
  const files = allLicenseFiles(folder);
  const mit = files.filter((file) => /mit/i.test(file));
  const hasChoice = / OR |\//.test(license) && !license.includes(" AND ");
  if (!hasChoice || mit.length === 0) return files;
  return [...mit, ...files.filter((file) => /^notice/i.test(file))];
}

function licenseText(item) {
  const texts = licenseFiles(item).map((file) =>
    readFileSync(join(item.folder, file), "utf8").trim(),
  );
  return (
    texts.join("\n\n") ||
    `The package has no license file. It names this license: ${item.license}`
  );
}

const cratesByFolder = new Map(
  TARGETS.flatMap(crates).map((crate) => [crate.folder, crate]),
);
const packages = [...cratesByFolder.values(), ...npmPackages()].map((item) => ({
  ...item,
  text: licenseText(item),
}));
packages.push({
  name: "Can I email",
  version: "data",
  license: "MIT",
  source: "https://www.caniemail.com",
  text: JSON.parse(readFileSync(CLIENT_SUPPORT, "utf8")).license,
});
packages.sort((a, b) => a.name.localeCompare(b.name, "en"));

const sections = Map.groupBy(packages, ({ text }) => text);
const output = [
  "Mailwerk includes the packages below. Each address has the source code.",
];
for (const [text, items] of sections) {
  const names = items.map(
    ({ name, version, license, source }) =>
      `${name} ${version} (${license}) ${source}`,
  );
  output.push(RULE, names.join("\n"), text);
}
writeFileSync(OUTPUT, `${output.join("\n\n")}\n`);
console.log(`${packages.length} packages, ${sections.size} license texts`);
