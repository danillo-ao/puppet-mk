// Adds this machine's build to a release's updater manifest (latest.json, spec 6).
// Each OS is built on its own machine (Linux in Docker on the Mac), so `make release` downloads the manifest, merges its
// platform in here, and uploads it again.
//
//   node scripts/updater-manifest.mjs <version> <host-triple> <owner/repo> <out-dir> <bundle>
//
// <bundle> is the signed updater artifact (macOS .app.tar.gz, Windows NSIS -setup.exe, Linux .deb) with
// its .sig beside it. It is copied into <out-dir> under a name without spaces, so the asset
// name on GitHub is predictable and an arm64 and an x64 build never clobber each other.
import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { extname, join } from "node:path";

const [version, triple, repo, outDir, ...bundles] = process.argv.slice(2);
if (!repo || !outDir || bundles.length !== 1) {
  console.error(`usage: updater-manifest.mjs <version> <host-triple> <owner/repo> <out-dir> <bundle>; got ${bundles.length} bundles`);
  process.exit(1);
}
const [bundle] = bundles;

// aarch64-apple-darwin → darwin-aarch64, x86_64-pc-windows-msvc → windows-x86_64: Tauri's keys.
const [arch, , os] = triple.split("-");
const platform = `${os}-${arch}`;
const ext = bundle.endsWith(".app.tar.gz") ? ".app.tar.gz" : extname(bundle);
const asset = `puppet-mk_${version}_${platform}${ext}`;
copyFileSync(bundle, join(outDir, asset));

const path = join(outDir, "latest.json");
const manifest = existsSync(path) ? JSON.parse(readFileSync(path, "utf8")) : { platforms: {} };
manifest.version = version;
manifest.notes = `Puppet MK v${version}`;
manifest.pub_date = new Date().toISOString();
manifest.platforms[platform] = {
  signature: readFileSync(`${bundle}.sig`, "utf8").trim(),
  url: `https://github.com/${repo}/releases/download/v${version}/${asset}`,
};
writeFileSync(path, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`latest.json: ${Object.keys(manifest.platforms).join(", ")}`);
