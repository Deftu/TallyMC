// Defign isn't published, so the dashboard carries a built copy in vendor/defign. Run this after
// rebuilding Defign (`pnpm build` in its repo). Override the source with DEFIGN_DIR if the repos
// aren't laid out side by side.
import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const source = resolve(process.env.DEFIGN_DIR ?? join(root, "..", "..", "Defign", "Defign"));
const target = join(root, "vendor", "defign");

if (!existsSync(join(source, "dist", "css"))) {
    console.error(`No built Defign at ${source}. Run "pnpm build" there first, or set DEFIGN_DIR.`);
    process.exit(1);
}

rmSync(join(target, "dist"), { recursive: true, force: true });
cpSync(join(source, "dist", "css"), join(target, "dist", "css"), { recursive: true });
cpSync(join(source, "LICENSE.md"), join(target, "LICENSE.md"));

const upstream = JSON.parse(readFileSync(join(source, "package.json"), "utf8"));
const pkg = JSON.parse(readFileSync(join(target, "package.json"), "utf8"));
pkg.version = upstream.version;
pkg.dependencies = upstream.dependencies;
pkg.exports = Object.fromEntries(
    Object.entries(upstream.exports).filter(([, path]) => typeof path === "string" && path.startsWith("./dist/css/"))
);
writeFileSync(join(target, "package.json"), JSON.stringify(pkg, null, 4) + "\n");

console.log(`Synced Defign ${upstream.version} from ${source}`);
