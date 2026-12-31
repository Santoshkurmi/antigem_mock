import assert from "node:assert/strict"
import {readFileSync,readdirSync} from "node:fs"
import {join} from "node:path"
import {fileURLToPath} from "node:url"

const root=fileURLToPath(new URL(".",import.meta.url))
const lock=readFileSync(join(root,"pnpm-lock.yaml"),"utf8")
const manifest=JSON.parse(readFileSync(join(root,"package.json"),"utf8"))
assert(manifest.private && !manifest.dependencies && !manifest.scripts)
assert(!/react|preact|git\+|tarball:|\blink:|\bfile:/i.test(lock+JSON.stringify(manifest)))
assert.equal(lock.match(/resolution: \{integrity: sha512-/g)?.length,75)
const licenses=new Set(["MIT","Apache-2.0","BSD-3-Clause","Unlicense"])
const store=join(root,"node_modules",".pnpm")
const dirs=path=>readdirSync(path,{withFileTypes:true}).filter(e=>e.isDirectory()&&!e.name.startsWith(".")).map(e=>e.name)
let installed=0
for(const entry of dirs(store)){
  if(entry==="node_modules")continue
  const base=join(store,entry,"node_modules")
  for(const prefix of dirs(base)){
    const names=prefix.startsWith("@")?dirs(join(base,prefix)).map(name=>prefix+"/"+name):[prefix]
    for(const name of names){
      const pkg=JSON.parse(readFileSync(join(base,name,"package.json"),"utf8"))
      assert(pkg.name===name && lock.includes(name+"@"+pkg.version) && licenses.has(pkg.license),name)
      installed++
    }
  }
}
assert.equal(installed,55)
console.log("M47: 75 integrity pins and 55 installed test packages reviewed on Linux x86_64")
