import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
const read=path=>readFile(new URL(path,import.meta.url),"utf8")
const pkg=JSON.parse(await read("package.json"))
const lock=await read("pnpm-lock.yaml")
assert(pkg.private&&pkg.devDependencies["@asyncapi/specs"]==="6.11.1"&&pkg.devDependencies["@apidevtools/openapi-schemas"]==="2.1.0")
assert(!/react|preact|git\+|tarball:/i.test(lock))
const entries=[...lock.split("\nsnapshots:")[0].matchAll(/^  '?(\S+?)@(\d[\d.]+)'?:\n    resolution: \{integrity: sha512-/gm)]
assert.equal(entries.length,3)
for(const [,name,version]of entries){
  const path="./node_modules/.pnpm/"+name.replace("/","+")+"@"+version+"/node_modules/"+name+"/package.json"
  const data=JSON.parse(await read(path))
  assert.equal(data.name,name)
  assert.equal(data.version,version)
  assert(["MIT","ISC","Apache-2.0"].includes(data.license),name)
}
console.log("M59: 3 pinned, test-only client packages reviewed")
