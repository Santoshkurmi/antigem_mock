import {readFile} from "node:fs/promises"
import {readFileSync} from "node:fs"
import {pathToFileURL} from "node:url"
import {resolve} from "node:path"
import assert from "node:assert/strict"

const {invoke}=await import(pathToFileURL(resolve("client.mjs")))
const {verifyOperation,verifyAll}=await import(pathToFileURL(resolve("contract.mjs")))
const load=async name=>JSON.parse(await readFile(name+".json","utf8"))
const bundle=await load("bundle"), collection=await load("collection"), mapping=await load("mapping")
const {origin,headers,source}=JSON.parse(readFileSync(0,"utf8"))
assert.equal(new URL(origin).hostname,"127.0.0.1")
assert.equal(bundle.source,source)
assert.equal(bundle.source,collection.source)
assert.equal(Object.keys(bundle.operations).length,collection.requests.length)
const submit=async request=>{
  const path=mapping.mounts[request.service]+request.path
  assert(path.startsWith("/services/v1/"))
  const result=await fetch(origin+path,{method:request.method,headers:{...headers,"Content-Type":request.media},
    body:JSON.stringify(request.body),redirect:"error",signal:AbortSignal.timeout(2500)})
  return {status:result.status,body:await result.json()}
}
const id=collection.requests.find(v=>v.method==="POST" && v.path==="/api/orders").operation
const request={items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}
const success=await invoke(collection,id,submit,{body:request})
const rejected=await invoke(collection,id,submit,{body:{items:[]}})
assert.equal(success.body.total_cents,1120)
assert.equal(rejected.status,422)
const result={source,request,success,failures:[rejected.status]}
assert.deepEqual(verifyOperation(bundle,id,result),[id+".success",id+".failure"])
assert.throws(()=>verifyOperation(bundle,id,{...result,success:{...success,body:{...success.body,total_cents:"1120"}}}),/type/)
assert.throws(()=>verifyOperation(bundle,id,{...result,failures:[]}),/missing failure path/)
assert.throws(()=>verifyOperation(bundle,id,{...result,defaults:{price:200}}),/changed default/)
assert.throws(()=>verifyOperation(bundle,id,{...result,source:"stale"}),/stale source/)
assert.throws(()=>verifyAll(bundle,{[id]:result}),/stale source/)
console.log("M60: independent transport checked 201, 422 and 1120 cents, rejected wrong field, lost failure, default drift, stale input and incomplete observations")
