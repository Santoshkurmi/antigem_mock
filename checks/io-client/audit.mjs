import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
const read=path=>readFile(new URL(path,import.meta.url),"utf8")
const pkg=JSON.parse(await read("package.json"))
const lock=await read("pnpm-lock.yaml")
assert(pkg.private&&pkg.devDependencies["socket.io-client"]==="4.8.4")
assert(!/react|preact|git\+|tarball:/i.test(lock))
const entries=[...lock.split("\nsnapshots:")[0].matchAll(/^  '?(\S+?)@(\d[\d.]+)'?:\n    resolution: \{integrity: sha512-/gm)]
assert.equal(entries.length,9)
for(const [,name,version]of entries){
  const path="./node_modules/.pnpm/"+name.replace("/","+")+"@"+version+"/node_modules/"+name+"/package.json"
  const data=JSON.parse(await read(path))
  assert.equal(data.name,name)
  assert.equal(data.version,version)
  assert(["MIT","ISC","Apache-2.0"].includes(data.license),name)
}
console.log("M57: 9 pinned, test-only client packages reviewed")
