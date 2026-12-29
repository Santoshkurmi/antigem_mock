import {readFileSync, readdirSync, statSync} from "node:fs"
import assert from "node:assert/strict"

const text = path => readFileSync(path, "utf8")
const packages = JSON.parse(text("package.json"))
const banned = /(?:^|[/'" \n])(?:react|react-dom|preact|react-is|react-reconciler|react-refresh|@vitejs\/plugin-react)(?:$|['":@/ ])/im
for (const manifest of [JSON.stringify(packages.dependencies), JSON.stringify(packages.devDependencies), text("pnpm-lock.yaml")]) {
  assert(!banned.test(manifest), "excluded dependency in frontend graph")
}
assert(packages.dependencies["solid-js"])
assert.deepEqual(readdirSync("dist").sort(), ["index.html","studio.css","studio.js"])
const assets = readdirSync("dist").map(f => text("dist/"+f)).join("\n")
assert(!/React\.createElement|__REACT_DEVTOOLS|react\.element|react-dom|preact\/compat/.test(assets))
assert(!/(?:src=|href=|url\()["']?(?:https?:|\/\/)/i.test(assets))
const bytes = readdirSync("dist").reduce((n, f) => n + statSync("dist/"+f).size, 0)
assert(bytes < 160 * 1024, "inspect bundle growth")
console.log("D04: Solid-only bundle, local assets,", bytes, "bytes")
