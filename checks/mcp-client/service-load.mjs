// Two independent operators race a reversible change to a disposable project.
import {Client} from "@modelcontextprotocol/client"
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio"
import {once} from "node:events"
import {resolve} from "node:path"
import {readFile} from "node:fs/promises"
import assert from "node:assert/strict"

const [exe,ready]=process.argv.slice(2)
const {workloads}=JSON.parse(await readFile("checks/service-load.json","utf8"))
const {operators,rounds}=workloads.editing
const version="2025-11-25"
const slot="editing"
const clients=[]
async function tool(c,name,args,allow=false){
  const response=await c.callTool({name:"service_project_"+name,arguments:{slot,...args}})
  if(!allow)assert(!response.isError,name+" "+response.structuredContent?.error?.code)
  return response.structuredContent
}
try{
  for(let i=0;i<operators;i++){
    const c=new Client({name:"reviewer"+i,version:"1.0.0"},{supportedProtocolVersions:[version],
      versionNegotiation:{mode:"legacy"},capabilities:{},logger:{}})
    clients.push(c)
    await c.connect(new StdioClientTransport({command:resolve(exe),args:["mcp","--operator",ready,"--projects","--write"],
      env:{PATH:"/usr/bin:/bin",ANTIGEM_NO_UPDATE:"1"},stderr:"inherit"}))
  }
  const [a]=clients
  const before=await tool(a,"open",{})
  const start=once(process.stdin,"data")
  console.log("ready")
  await start
  process.stdin.pause()
  const elapsed=[]
  let expected=before.summary.revision
  for(let round=0;round<rounds;round++){
    const operations=clients.map((_,index)=>({expected,changes:[{op:"put",kind:"collections",value:{
      id:"reader",service:"inventory",method:"GET",account:"default",path:"/items/p"+(index+1)+"?region=north"}}]}))
    const plans=[]
    for(const [i,client] of clients.entries())plans.push(await tool(client,"draft",operations[i]))
    const outcomes=await Promise.all(clients.map(async(c,i)=>{
      const t=performance.now()
      const result=await tool(c,"save",{...operations[i],reviewed:plans[i].review},true)
      elapsed.push(performance.now()-t)
      return result
    }))
    assert.equal(outcomes.filter(v=>v.error?.code==="project_conflict").length,operators-1)
    assert.equal(outcomes.filter(v=>v.revision===expected+1).length,1)
    const cleanup={expected:++expected,changes:[{op:"remove",kind:"collections",id:"reader"}]}
    const preview=await tool(a,"draft",cleanup)
    assert.equal((await tool(a,"save",{...cleanup,reviewed:preview.review})).revision,++expected)
  }
  const after=await tool(a,"open",{})
  assert.equal(after.summary.revision,expected)
  assert.deepEqual(after.project,before.project)
  async function suiteTool(name,args){
    const row=await a.callTool({name:"service_client_suite_"+name,arguments:args})
    assert(!row.isError,name+" "+row.structuredContent?.error?.code)
    return row.structuredContent
  }
  const {suite}=await suiteTool("template",{name:"inventory"})
  const measure=async profile=>{
    const batch={expected:1,profile,suite}
    const plan=await suiteTool("validate",{batch})
    const {id}=await suiteTool("run",{batch,reviewed:plan.review})
    for(let i=0;i<150;i++){
      const row=await suiteTool("status",{id})
      if(row.state!=="running")return row
      await new Promise(resolve=>setTimeout(resolve,15))
    }
    throw Error("suite timeout")
  }
  const first=await measure(workloads.suite)
  assert(first.passed,JSON.stringify(first.measurement))
  const low=await measure({...workloads.suite,p95_us:1})
  assert(!low.passed&&low.measurement.limits_failed.includes("latency"))
  const comparison=await suiteTool("compare",{first:first.id,second:low.id})
  assert(comparison.comparable&&comparison.rate_ratio>0)
  assert.deepEqual((await suiteTool("restore",{id:low.id})).profile,{...workloads.suite,p95_us:1})
  console.log(JSON.stringify({elapsed,conflicts:(operators-1)*rounds,commits:rounds*2,measured:first.measurement.received}))
}finally{await Promise.allSettled(clients.map(c=>c.close()))}
