import {readFileSync, readdirSync, statSync} from "node:fs"
import assert from "node:assert/strict"

const text = path => readFileSync(path, "utf8")
const packages = JSON.parse(text("package.json"))
const banned = /(?:^|[/'" \n])(?:react|react-dom|preact|react-is|react-reconciler|react-refresh|@vitejs\/plugin-react)(?:$|['":@/ ])/im
for (const manifest of [JSON.stringify(packages.dependencies), JSON.stringify(packages.devDependencies), text("pnpm-lock.yaml")]) {
  assert(!banned.test(manifest), "excluded dependency in frontend graph")
}
assert(packages.dependencies["solid-js"])
const initial=["index.html","studio.css","studio.js"]
const files=readdirSync("dist")
assert(initial.every(name=>files.includes(name)))
const lazy=files.filter(name=>!initial.includes(name))
assert(lazy.every(f=>/^view-[a-zA-Z0-9_-]+\.js$/.test(f)),"unrecognized lazy asset")
const assets = readdirSync("dist").map(f => text("dist/"+f)).join("\n")
assert(!/React\.createElement|__REACT_DEVTOOLS|react\.element|react-dom|preact\/compat/.test(assets))
assert(!/(?:src=|href=|url\()["']?(?:https?:|\/\/)/i.test(assets))
const bytes = readdirSync("dist").reduce((n, f) => n + statSync("dist/"+f).size, 0)
const boot=initial.reduce((n,f)=>n+statSync("dist/"+f).size,0)
assert(boot<160*1024, "inspect initial bundle growth")
for(const name of lazy)assert(statSync("dist/"+name).size<160*1024,"inspect lazy bundle growth")
assert(bytes<768*1024,"review total embedded assets")
console.log("Initial load",boot,"bytes. Lazy modules",lazy.length)
console.log("D04: Solid-only bundle, local assets,", bytes, "bytes")

// M46. A new download mechanism needs a separate boundary review.
const source=readdirSync("src",{recursive:true}).filter(f=>/\.tsx?$/.test(f))
for(const name of source){
  const code=text("src/"+name)
  assert(!/\b(?:localStorage|sessionStorage|indexedDB|innerHTML|sendBeacon)\b/.test(code),"review data sink in "+name)
  if(name!=="exports.ts")assert(!/createObjectURL|\.download\s*=|showSaveFilePicker/.test(code),"unreviewed file sink in "+name)
}
assert.equal(text("src/exports.ts").match(/URL\.createObjectURL/g)?.length,1)

// Exercise the actual download boundary without granting file access.
const {artifact,download,exportBlocked}=await import("./src/exports.ts")
let clicked=0
globalThis.document={createElement(tag){
  assert.equal(tag,"a")
  return {click(){clicked++}}
}}
for(const [name,value] of [
  ["scenario.json","SECRET_SENTINEL"],
  ["identity.json",Buffer.from("mock-test-app-synthetic:fixture").toString("base64")],
  ["manual.json",{events:[{bytes:[...Buffer.from("PRIV")]},{bytes:[...Buffer.from("ATE_MARKER")]}]}],
  ["secret_sentinel.csv",{}],
  ["draft.yaml",{Authorization:"Bearer dummy"}],
  ["result.xml","mock-viewer-synthetic"],
]){
  download(name,value)
  assert(exportBlocked())
  assert.equal(clicked,0)
}
artifact("report.html","text/html","<p>Reviewed synthetic result</p>")
assert(!exportBlocked())
assert.equal(clicked,1)
console.log("M46: guarded exports, split frames and clean result passed")
