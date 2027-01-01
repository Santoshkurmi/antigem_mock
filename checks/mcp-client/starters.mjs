/** Take the guided path on independent named streams. */
import {session} from "./share.mjs"
import {readFile} from "node:fs/promises"
import {setTimeout as sleep} from "node:timers/promises"
import assert from "node:assert/strict"

await session(async({grant,connect,tool,admin})=>{
  grant("author",[],{preset:"designer",calls:150})
  grant("checks",[],{preset:"runner",calls:300})
  const author=await connect("author"),tester=await connect("checks")
  const design=(...args)=>tool(author,...args)
  const test=(action,args)=>tool(tester,"client_collection_"+action,args)
  const items=(await design("templates",{name:"starters"})).starters
  assert.deepEqual(items.map(x=>x.id),["inventory","shop","chat","media","saas","ledger","telemetry"])
  const preset=JSON.parse((await tester.readResource({uri:"antigem://operator/operations/templates"})).contents[0].text)
  const names=preset.inputSchema.properties.name.enum
  assert(items.every(x=>x.available&&names.includes("starter_"+x.id)))
  await assert.rejects(tester.callTool({name:"service_activate",arguments:{}}))
  for(const item of items){
    const slot=item.id
    const example=await design("templates",{name:"starter_"+slot})
    assert.deepEqual(example,JSON.parse(await readFile("examples/starters/"+slot+".json")))
    await design("project_create",{slot,starter:slot})
    const {project}=await design("project_open",{slot})
    assert.deepEqual(project.services,example.project.services.toSorted((a,b)=>a.id.localeCompare(b.id)))
    assert((await tool(tester,"project_validate",{slot})).passed)
    const {value:collection}=await design("project_read",{slot,kind:"collections",id:example.collection.id})
    assert.deepEqual(collection,example.collection)
    if(item.id!=="shop")continue
    const preview=await design("preview",{expected:0,project})
    const {revision:expected}=await design("activate",{expected:0,project,reviewed:preview.review})
    const batch={environment:"local",collection}
    await test("validate",batch)
    const {handle}=await test("bind",{service:collection.service,alias:collection.binding,subject:example.subject,expected,ttl_seconds:45})
    const {id}=await test("run",{batch:{...batch,expected,handle}})
    let result
    for(let i=0;i<120;i++){
      result=await test("status",{id})
      if(result.state!=="running")break
      await sleep(30)
    }
    assert.equal(result.passed,true)
    await test("unbind",{handle})
    const {staged}=await design("reference_prepare",{expected})
    await design("reference_commit",{expected,id:staged.id})
    assert((await design("reference_read",{id:staged.id,format:"openapi"})).text.includes("orders"))
  }
  admin("revoke",{name:"checks"})
  await tool(tester,"status",{},"operator_denied")
  admin("revoke",{name:"author"})
  console.log("M64: independent designer and runner created and validated all starter folders, checked a buyer collection and generated the reference")
})
