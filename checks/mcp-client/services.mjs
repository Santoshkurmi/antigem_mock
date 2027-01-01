/** Management tools are separate from the synthetic MCP peer. */
import {Client} from "@modelcontextprotocol/client"
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio"
import {spawn,execFileSync} from "node:child_process"
import {mkdtemp, readFile, rm, writeFile} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join, resolve} from "node:path"
import {createInterface} from "node:readline"
import {once} from "node:events"
import {createConnection} from "node:net"
import {createServer} from "node:http"
import {randomBytes} from "node:crypto"
import assert from "node:assert/strict"

const exe = resolve(process.argv[2])
const temp = await mkdtemp(join(tmpdir(), "service-operator-"))
const ready = join(temp, "instance.json")
const peer=createServer((req,res)=>{res.setHeader("content-type","application/json");res.end('{"approved":true}')})
peer.listen(0,"127.0.0.1")
await once(peer,"listening")
const targetFile=join(temp,"profiles.json")
await writeFile(targetFile,JSON.stringify({schema:"antigem.targets/v1",targets:[{
  id:"echo",kind:"fixture",host:"127.0.0.1",address:"127.0.0.1",port:peer.address().port,transport:"http",
  methods:["GET"],paths:["/echo"],effect:"read",data:"synthetic",ttl_seconds:90,calls:4,per_second:4,operators:["owner"]
}]}),{mode:0o600})
const actionsFile=join(temp,"actions.json")
const thumbnail=JSON.parse(await readFile("examples/service-actions.json","utf8")).actions[0]
const adapter={...thumbnail,id:"approval",fields:["approved"],retain:true,
  output:{type:"object",required:["approved"],properties:{approved:{type:"boolean"}}},fixture:{approved:false},
  adapter:{kind:"http",port:peer.address().port,path:"/echo"}}
await writeFile(actionsFile,JSON.stringify({schema:"antigem.actions/v1",actions:[adapter]}),{mode:0o600})
const server = spawn(exe, ["serve", "--services", "--scripts", "--service-actions", actionsFile, "--service-root", temp, "--service-git", await mkdtemp(join(temp,"repo-")), "--ready", ready, "--client-targets",targetFile], {stdio:["ignore","pipe","inherit"]})
const lines = createInterface(server.stdout)
// Subscribe before yielding to fixture I/O. A fast server emits readiness only once.
const firstLine = once(lines,"line")
const closed = once(server,"exit")
const version = "2025-11-25"
const project = JSON.parse(await readFile("examples/services.json", "utf8"))
const sample = {method:"GET", target:"/services/v1/inventory/items/p1?region=north", account:"default"}
const clients = []
async function connect(write,files=false,identities=false,delegate=null) {
  const c = new Client({name:"independent-operator",version:"1.0.0"}, {
    supportedProtocolVersions:[version], versionNegotiation:{mode:"legacy"},capabilities:{},logger:{}
  })
  clients.push(c)
  await c.connect(new StdioClientTransport({command:exe,
    args:delegate?["mcp","--operator",ready,"--delegate",delegate]:["mcp","--operator",ready,...(write?["--write"]:[]),...(files?["--projects"]:[]),...(identities?["--identities"]:[])],
    env:{PATH:"/usr/bin:/bin",ANTIGEM_NO_UPDATE:"1"}, stderr:"inherit"}))
  assert.equal(c.getNegotiatedProtocolVersion(),version)
  assert.equal(c.getServerVersion().name,"antigem-service-operator")
  return c
}
async function tool(c, name, args={}, fails=false) {
  const r = await c.callTool({name:"service_"+name,arguments:args}).catch(e=>{throw new Error("MCP call failed for "+name,{cause:e})})
  assert.equal(Boolean(r.isError), fails, name+" "+(r.structuredContent?.error?.code??""))
  assert.deepEqual(r.structuredContent,JSON.parse(r.content[0].text))
  return r.structuredContent
}
try {
  const [line] = await Promise.race([firstLine,closed.then(()=>{throw Error("startup failed")})])
  const info = JSON.parse(line)
  const reader = await connect(false), writer = await connect(true)
  assert.deepEqual((await reader.listTools()).tools.map(t=>t.name),["service_status","service_import","service_preview","service_validate","service_cases","service_openapi_import","service_openapi_export"])
  assert.equal((await writer.listTools()).tools.length,10)
  await assert.rejects(reader.callTool({name:"service_activate",arguments:{}}))
  await assert.rejects(reader.callTool({name:"service_status",arguments:{action:"drain",expected:0}}))
  const inspect = await connect(false,true), author = await connect(true,true)
  const available = (await inspect.listTools()).tools.map(t=>t.name)
  assert(available.includes("service_project_open") && !available.includes("service_project_save"))
  await assert.rejects(inspect.callTool({name:"service_project_create",arguments:{slot:"shop"}}))
  await assert.rejects(writer.callTool({name:"service_project_open",arguments:{slot:"shop"}}))
  assert.equal((await tool(inspect,"project_capabilities")).schema,"antigem.project/v1")
  const starter=await tool(author,"project_create",{slot:"shop"})
  assert.equal(starter.revision,1)
  assert.deepEqual((await tool(inspect,"project_open",{slot:"shop"})).project,project)
  assert.equal((await tool(inspect,"project_read",{slot:"shop",kind:"collections",id:"stock"})).value.service,"inventory")
  const edit={slot:"shop",expected:1,changes:[{op:"rename",kind:"services",id:"inventory",to:"warehouse"}]}
  const plan=await tool(inspect,"project_draft",edit)
  assert(plan.impact.includes("collections/stock"))
  assert(plan.validation.passed)
  const save={...edit,reviewed:plan.review}
  assert.equal((await tool(author,"project_save",save)).receipt,plan.summary.receipt)
  assert.equal((await tool(author,"project_save",save,true)).error.code,"project_conflict")
  const copy=await tool(author,"project_clone",{slot:"shop",to:"second",expected:2})
  assert.equal(copy.digest,plan.summary.digest)
  assert.equal((await tool(inspect,"project_validate",{slot:"second"})).passed,true)
  assert.deepEqual((await tool(author,"project_recover",{slot:"shop"})).retained,[])
  assert.equal((await tool(reader,"status")).active,null)
  console.log("M50A: MCP project scopes, receipts, conflict, clone and synthetic test passed")
  const typed = JSON.parse(await readFile("examples/http-service.json","utf8"))
  const typedSample={method:"POST",target:"/services/v1/catalog/v1/stores/12/search?tag=blue&filter[price][gte]=50",
    account:"default",content_type:"application/x-www-form-urlencoded",raw:"q=data&active=true"}
  const compared = await tool(reader,"preview",{project:typed, expected:0, sample:typedSample,
    versus:{...typedSample,raw:"q=masked-text&active=true"}})
  assert.deepEqual(compared.comparison.changed,["phrase"])
  assert.equal(compared.comparison.same_body,false)
  assert(!JSON.stringify(compared).includes("masked-text"))
  await tool(author,"project_create",{slot:"forms",project:typed})
  const formEdit={slot:"forms",expected:1,changes:[
    {op:"put",kind:"collections",value:{id:"filter",service:"catalog",path:typedSample.target.slice("/services/v1/catalog".length),
      method:"POST",account:"default",content_type:typedSample.content_type,raw:typedSample.raw}},
    {op:"put",kind:"tests",value:{id:"matching",request:"filter",status:200,
      json:{store:12,minimum:50,labels:["blue"],query:"data",active:true,locale:null,theme:null}}}
  ]}
  const review=await tool(inspect,"project_draft",formEdit)
  assert(review.validation.passed)
  await tool(author,"project_save",{...formEdit,reviewed:review.review})
  assert((await tool(inspect,"project_validate",{slot:"forms"})).passed)
  console.log("M51: MCP form project, masked input comparison and stored expectation passed")
  const source = await tool(reader,"import",{id:"shop",service:"inventory",document:project.services[0].document})
  assert.equal(source.activatable,true)
  const draft = await tool(reader,"preview",{project,expected:0,sample})
  assert.equal(draft.decision.status,200)
  assert.equal((await tool(reader,"status")).revision,0)
  const approve = {expected:0,project,reviewed:draft.review}
  const active = await tool(writer,"activate",approve)
  assert.equal(active.revision,1)
  assert.equal((await tool(writer,"activate",approve,true)).error.code,"service_revision")
  const keys = JSON.parse(await readFile(info.credentials,"utf8"))
  const res = await fetch(info.data+sample.target,{headers:{Authorization:"Bearer "+keys.test},redirect:"error"})
  assert.equal(res.status,200)
  assert.equal(res.headers.get("x-service-revision"),"1")
  const raw = Buffer.from(await res.arrayBuffer())
  assert.equal(raw.toString("base64"),draft.response.base64)
  assert.deepEqual(JSON.parse(raw),{item:"p1",available:true})
  const inventoryCase=(await tool(inspect,"client_collection_template",{name:"inventory"})).collection
  const casePlan={collection:inventoryCase,environment:"local",csv:"sku\np2\np7"}
  assert.equal((await tool(inspect,"client_collection_validate",casePlan)).rows,2)
  await assert.rejects(inspect.callTool({name:"service_client_collection_run",arguments:{batch:{...casePlan,expected:1}}}))
  assert.equal((await tool(author,"client_collection_run",{batch:{...casePlan,expected:0}},true)).error.code,"service_revision")
  {
    const versions=await tool(inspect,"client_exchange_formats")
    assert.equal(versions.postman,"2.1.0")
    const formSource={format:"postman",id:"imported",service:"inventory",
      text:await readFile("examples/postman-collection.json","utf8"),environment:await readFile("examples/postman-environment.json","utf8")}
    const convert={input:formSource,current:inventoryCase}
    await assert.rejects(inspect.callTool({name:"service_client_exchange_begin",arguments:convert}))
    const cancelled=await tool(author,"client_exchange_begin",convert)
    await tool(author,"client_exchange_step",{id:cancelled.id,count:1})
    assert.equal((await tool(author,"client_exchange_cancel",{id:cancelled.id})).state,"cancelled")
    const staging=await tool(author,"client_exchange_begin",convert)
    const converted=await tool(author,"client_exchange_step",{id:staging.id,count:8})
    assert.equal(converted.report.scripts_enabled,false)
    assert.equal(converted.draft,undefined)
    const seal={id:staging.id,reviewed:converted.review,current:inventoryCase}
    assert.equal((await tool(author,"client_exchange_accept",{...seal,current:{...inventoryCase,id:"stale"}},true)).error.code,"collection_stale")
    const adopted=await tool(author,"client_exchange_accept",seal)
    const portable=await tool(author,"client_exchange_export",{format:"postman",environment:"local",collection:adopted.draft})
    assert(!JSON.stringify(portable).includes("pm.test"))
    assert.equal((await tool(author,"client_exchange_source",{id:staging.id})).source.text,formSource.text)
    assert.deepEqual((await tool(author,"client_exchange_rollback",{id:staging.id,current:adopted.draft})).draft,inventoryCase)
    assert.equal((await tool(reader,"status")).revision,1)
    console.log("M54B: staged MCP import, interruption, review, script exclusion, export and rollback passed")
  }
  const localRequest={request:{method:"GET",url:sample.target,keep:true}}
  const pollTool=async(name,args,test)=>{
    for(let i=0;i<100;i++){
      const answer=await tool(author,name,args)
      if(test(answer))return answer
      await new Promise(r=>setTimeout(r,12))
    }
    throw Error("operator client timeout")
  }
  {
    const names=(await author.listTools()).tools.map(t=>t.name)
    assert(names.includes("service_action_review") && !names.includes("service_action_decide") && !names.includes("service_action_reconcile"))
    const expected=1,scope={key_id:keys.id,tenant:"default",actor:"default",service:"inventory",run:"main"}
    const fixture={expected,scope,request:{id:"shot",name:"thumbnail",input:{image:"synthetic.png"},mode:"fixture"}}
    await assert.rejects(inspect.callTool({name:"service_action_define",arguments:{expected,profile:thumbnail}}))
    await tool(author,"action_define",{expected,profile:thumbnail})
    assert.equal((await tool(author,"action_invoke",{...fixture,expected:0},true)).error.code,"action_stale")
    const preview=await tool(author,"action_invoke",fixture)
    const receipt=await pollTool("action_result",{receipt:preview.receipt},r=>r.state==="complete")
    const wire=await fetch(info.data+"/services/v1/inventory/_actions/thumbnail/shot",{headers:{Authorization:"Bearer "+keys.test}})
    assert.deepEqual((await wire.json()).result,receipt.result)
    const manual={...thumbnail,id:"decision",adapter:{kind:"manual"}}
    await tool(author,"action_define",{expected,profile:manual})
    const paused=await tool(author,"action_invoke",{...fixture,request:{...fixture.request,id:"ask",name:"decision",mode:"manual"}})
    await tool(author,"action_cancel",{expected,receipt:paused.receipt})
    await pollTool("action_result",{receipt:paused.receipt},r=>r.state==="cancelled")
    const live={...fixture,request:{...fixture.request,id:"oneuse",name:"approval",mode:"record"}}
    const plan=await tool(author,"action_review",{...live,via:"operator"})
    const decision={expected,receipt:plan.receipt,reviewed:plan.review,approve:true}
    assert.equal((await tool(author,"action_invoke",live,true)).error.code,"action_denied")
    await assert.rejects(author.callTool({name:"service_action_decide",arguments:decision}))
    assert.equal((await tool(inspect,"action_status")).approvals[0].details,undefined)
    const host=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/service-actions","-"],
      {input:JSON.stringify({action:"action_decide",...decision})}))
    assert(host.approvals[0].approved)
    const started=await tool(author,"action_invoke",live)
    assert((await pollTool("action_result",{receipt:started.receipt},r=>r.state==="complete")).result.approved)
    const copy=await tool(author,"action_invoke",{...live,request:{...live.request,id:"readback",mode:"replay",source:started.receipt}})
    assert((await pollTool("action_result",{receipt:copy.receipt},r=>r.state==="complete")).result.approved)
    console.log("M55C: MCP fixture, manual cancellation, stale revision, reviewed local action, replay and independent receipt passed")
  }
  {
    const suite=(await tool(inspect,"client_suite_template",{name:"inventory"})).suite
    const batch={suite,expected:1}
    const validation=await tool(inspect,"client_suite_validate",{batch})
    const args={batch,reviewed:validation.review}
    await assert.rejects(inspect.callTool({name:"service_client_suite_run",arguments:args}))
    assert.equal((await tool(author,"client_suite_run",{...args,reviewed:"stale"},true)).error.code,"collection_stale")
    const start=await tool(author,"client_suite_run",args)
    const report=await pollTool("client_suite_status",{id:start.id},r=>r.state!=="running")
    assert(report.passed && report.results.length===3)
    assert(report.results.find(r=>r.negative).difference.actual===200)
    const saved=await tool(inspect,"client_suite_restore",{id:start.id})
    assert.deepEqual(saved.suite,suite)
    assert((await tool(inspect,"client_suite_report",{id:start.id,format:"junit"})).text.includes('tests="3"'))
    const draft=await tool(inspect,"client_suite_boundary",{service:"inventory",path:"/items",schema:{
      type:"object",required:["n"],properties:{n:{type:"integer",minimum:1}}},sample:{n:4}})
    assert(draft.review_required && draft.suite.cases.every(c=>c.steps[0].status===null))
    const slow=structuredClone(batch)
    slow.suite.cases[0].collection.steps[0].wait_ms=2500
    const plan=await tool(inspect,"client_suite_validate",{batch:slow})
    const running=await tool(author,"client_suite_run",{batch:slow,reviewed:plan.review})
    await tool(author,"client_suite_cancel",{id:running.id})
    await pollTool("client_suite_status",{id:running.id},r=>r.state==="cancelled")
    console.log("M56: MCP suite validation, permissions, negative detection, restore, JUnit, boundary drafts and cancellation passed")
  }
  {
    const policy={service:"inventory",actor:"tester",run:"observed",key_id:keys.id,synthetic:true,routes:["lookup"],
      request:[],response:["item","available"],query:["region"],limit:4,ttl_ms:60000}
    const proposed=await tool(author,"trace_review",{expected:1,policy})
    const decision={expected:1,reviewed:proposed.pending.review,approve:true}
    await assert.rejects(author.callTool({name:"service_trace_decide",arguments:decision}))
    assert.equal((await tool(inspect,"trace_status")).session,null)
    const grant=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/service-traces","-"],
      {input:JSON.stringify({action:"trace_decide",...decision})}))
    assert.equal(grant.session.remaining,4)
    for(const item of ["p1","p2"]){
      const reply=await fetch(info.data+"/services/v1/inventory/items/"+item+"?region=north",{headers:{
        Authorization:"Bearer "+keys.test,"X-Mock-Actor":"tester","X-Mock-Run":"observed"}})
      assert.equal((await reply.json()).item,item)
    }
    const records=(await pollTool("trace_status",{},v=>v.rows.length===2)).rows
    const [second,first]=records.map(v=>v.id)
    assert((await tool(inspect,"trace_compare",{first,second})).stimulus.path_changed)
    assert.equal((await tool(inspect,"trace_infer",{ids:[first,second]})).samples,2)
    assert((await tool(inspect,"trace_play",{id:first})).same)
    const reviewed=await tool(author,"trace_extract",{first,second,reduce:false,expected:1})
    assert(reviewed.review_required&&!reviewed.suite)
    assert((await tool(author,"trace_extract",{first,second,reduce:false,expected:1,reviewed:reviewed.review})).suite)
    const pending=await tool(inspect,"trace_export",{ids:[first,second]})
    assert((await tool(inspect,"trace_cancel",{ticket:pending.ticket})).cancelled)
    await tool(author,"trace_stop",{expected:1})
    assert.equal((await tool(author,"trace_purge",{expected:1})).rows.length,0)
    console.log("M56A: MCP capture request, independent host decision, real wire samples, comparison, dry replay, review, interrupted export and purge passed")
  }
  const firstRun=await tool(author,"client_collection_run",{batch:{...casePlan,expected:1,interrupt_after:"find"}})
  const progress=id=>pollTool("client_collection_status",{id},r=>r.state!=="running")
  const pausedRead=await progress(firstRun.id)
  assert.equal(pausedRead.state,"paused")
  await tool(author,"client_collection_resume",{id:firstRun.id,checkpoint:pausedRead.checkpoint})
  const verified=await progress(firstRun.id)
  assert.equal(verified.passed,true)
  assert.deepEqual(verified.results.map(row=>row.observed.seen),["p2","p7"])
  const repeat=await tool(author,"client_collection_rerun",{id:firstRun.id,select:[1,0]})
  assert((await progress(repeat.id)).passed)
  assert((await tool(author,"client_collection_compare",{first:firstRun.id,second:repeat.id})).identical)
  const sanitized=await tool(author,"client_collection_export",{collection:inventoryCase})
  assert.deepEqual(sanitized.collection,inventoryCase)
  assert(!sanitized.collection.handle)
  console.log("M54A: operator import, read checkpoint, CSV ordering, result comparison and clean export passed")
  {
    assert(available.includes("service_client_target_status")&&!available.includes("service_client_target_send"))
    const offered=(await author.listTools()).tools.map(t=>t.name)
    assert(!offered.includes("service_client_target_decide"))
    const target=await tool(author,"client_target_request",{profile:"echo"})
    const args={grant:target.id,request:{url:"/echo",method:"GET"}}
    assert.equal((await tool(inspect,"client_target_preview",args,true)).error.code,"client_grant_stale")
    await assert.rejects(author.callTool({name:"service_client_target_decide",arguments:{id:target.id,allow:true}}))
    const host=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/service-client","-"],
      {input:JSON.stringify({action:"client_target_decide",id:target.id,allow:true})}))
    assert.equal(host.state,"approved")
    const review=await tool(inspect,"client_target_preview",args)
    const approved={...args,reviewed:review.review}
    const job=await tool(author,"client_target_send",approved)
    const answer=await pollTool("client_target_result",{id:job.id},row=>row.state!=="pending")
    assert.equal(answer.status,200)
    assert.deepEqual(JSON.parse(Buffer.from(answer.base64,"base64")),{approved:true})
    assert.equal((await tool(author,"client_target_send",approved,true)).error.code,"client_grant_stale")
    assert.equal((await tool(author,"client_target_revoke",{id:target.id})).state,"revoked")
    console.log("M54C: MCP requested human approval, verified one-time target grant and gave up access")
  }
  assert(available.includes("service_client_preview")&&!available.includes("service_client_send"))
  assert.equal((await tool(inspect,"client_preview",localRequest)).url,info.data+sample.target)
  await assert.rejects(inspect.callTool({name:"service_client_send",arguments:localRequest}))
  assert.equal((await tool(author,"client_send",{request:{method:"GET",url:info.control+"/"}},true)).error.code,"client_destination_denied")
  const transfer=await tool(author,"client_send",localRequest)
  const done=await pollTool("client_result",{id:transfer.id},r=>r.state!=="pending")
  assert.equal(done.base64,raw.toString("base64"))
  assert.equal((await tool(inspect,"client_history")).entries.length,1)
  assert.equal((await tool(author,"client_compare",{first:transfer.id,second:transfer.id})).same_body,true)
  assert.equal((await tool(writer,"drain",{expected:1})).active,null)
  assert.deepEqual((await tool(writer,"restore",{expected:2})).active,active.active)
  const path = await readFile(ready)
  await writeFile(ready,JSON.stringify({...info,instance:"instance-different"}))
  assert.equal((await tool(reader,"status",{},true)).error.code,"operator_unavailable")
  await writeFile(ready,path)
  assert.equal((await tool(reader,"status")).revision,3)
  const reopened=await tool(inspect,"project_open",{slot:"second"})
  const live={expected:3,project:reopened.project}
  const next=await tool(reader,"preview",live)
  assert.equal(next.diff.added[0],"warehouse")
  const installed=await tool(writer,"activate",{...live,reviewed:next.review})
  assert.equal(installed.revision,4)
  const current=await fetch(info.data+sample.target.replace("inventory","warehouse"),{
    headers:{Authorization:"Bearer "+keys.test},redirect:"error"
  })
  assert.equal(current.status,200)
  assert.deepEqual(await current.json(),{item:"p1",available:true})
  const authReader=await connect(false,false,true), issuer=await connect(true,true,true)
  const policy=JSON.parse(await readFile("examples/service-identities.json","utf8"))
  await tool(issuer,"project_create",{slot:"protected",project:policy})
  const config={project:policy,expected:4}
  const req={method:"GET",target:"/services/v1/shop/shops/north/buyers/ada/orders",account:"default",
    principal:{subject:"ada",scheme:"bearer"}}
  const identityReview=await tool(authReader,"preview",{...config,sample:req})
  assert.equal(identityReview.decision.status,200)
  const denied=await tool(authReader,"preview",{...config,sample:{...req,target:req.target.replace("north","west")}},true)
  assert.equal(denied.error.code,"app_forbidden")
  await tool(issuer,"activate",{...config,reviewed:identityReview.review})
  const grant={expected:5,service:"shop",subject:"ada",key_id:1,ttl_ms:60000}
  await assert.rejects(authReader.callTool({name:"service_provision",arguments:grant}))
  const handle=await tool(issuer,"provision",grant)
  assert.deepEqual(Object.keys(handle).sort(),["expires_ms","handle","revision"])
  await assert.rejects(issuer.callTool({name:"service_reveal",arguments:{expected:5,handle:handle.handle}}))
  const actors=await tool(authReader,"identities")
  assert.equal(actors.entries.length,1)
  assert.equal(actors.entries[0].unclaimed,true)
  assert(!JSON.stringify(actors).includes("mock-test-"))
  assert.equal((await tool(issuer,"revoke",{handle:handle.handle,expected:5})).revoked,true)
  await tool(issuer,"provision",grant)
  assert.equal((await tool(issuer,"revoke_issuer",{service:"shop",expected:5})).revoked,1)
  console.log("M51A: identity preview, scoped issue and revocation with no MCP credential disclosure passed")
  const listing=JSON.parse(await readFile("examples/service-uploads.json","utf8"))
  const reference=listing.services[0].uploads.photo.fixtures[0]
  const uploadSample={method:"POST",account:"default",target:"/services/v1/listings/photo",fixture:reference}
  const scan=await tool(reader,"preview",{project:listing,expected:5,sample:uploadSample})
  assert.deepEqual(JSON.parse(Buffer.from(scan.response.base64,"base64")),{pixels:192,format:"png",label:"synthetic-chart"})
  await tool(author,"project_create",{slot:"photos",project:listing})
  const editFiles={slot:"photos",expected:1,changes:[
    {op:"put",kind:"collections",value:{id:"photo",service:"listings",method:"POST",account:"default",
      path:"/photo",fixture:reference}},
    {op:"put",kind:"tests",value:{id:"inspect",request:"photo",status:200,
      json:{pixels:192,format:"png",label:"synthetic-chart"}}}
  ]}
  const approvedFiles=await tool(inspect,"project_draft",editFiles)
  assert(approvedFiles.validation.passed)
  await tool(author,"project_save",{...editFiles,reviewed:approvedFiles.review})
  await tool(author,"project_clone",{slot:"photos",expected:2,to:"gallery"})
  assert((await tool(inspect,"project_validate",{slot:"gallery"})).passed)
  assert.equal((await tool(inspect,"attachments")).bytes,0)
  await tool(author,"activate",{project:listing,expected:5,reviewed:scan.review})
  const posted=await fetch(info.data+uploadSample.target,{method:"POST",headers:{Authorization:"Bearer "+keys.test,
    "Content-Type":"image/png","X-Mock-Run":"sample"},body:await readFile("fixtures/media/chart-16x12.png")})
  assert.equal(posted.status,200)
  assert.equal((await posted.json()).label,"synthetic-chart")
  assert.equal((await tool(inspect,"attachments")).files,1)
  const purge={expected:6,run:"sample",service:"listings",key_id:1}
  await assert.rejects(inspect.callTool({name:"service_purge_uploads",arguments:purge}))
  assert.equal((await tool(author,"purge_uploads",purge)).purged,1)
  console.log("M51B: approved fixture, portable clone, private upload and scoped purge passed")
  const contract = JSON.parse(await readFile("examples/service-contracts.json","utf8"))
  const booking=contract.services[0].contracts.book
  const context={path:{shop:1},body:{start:10,end:9,quantity:"7"}}
  const problem=await tool(reader,"validate",{contract:booking,context,language:"es"})
  assert.equal(problem.valid,false)
  assert.equal(problem.report.error.issues[0].code,"lt")
  await tool(author,"project_create",{slot:"delivery",project:contract})
  assert.deepEqual((await tool(inspect,"project_open",{slot:"delivery"})).project,contract)
  const openapi=JSON.parse(await readFile("examples/service-openapi.json","utf8"))
  const options={id:"shop",auth:"default",service:"store"}
  const converted=await tool(reader,"openapi_import",{...options,document:openapi})
  const result=await tool(reader,"openapi_export",{service:"store",project:converted.project,samples:converted.samples})
  const back=await tool(reader,"openapi_import",{...options,document:result.document})
  assert.deepEqual(back.project,converted.project)
  const tests=await tool(reader,"cases",{schema:converted.project.services[0].contracts.reserve.inputs.body,sample:converted.samples.reserve})
  assert(tests.review_required && tests.cases.some(c=>c.code==="maximum"))
  assert.equal((await tool(reader,"status")).revision,6)
  console.log("M51C: MCP field checks, inert project, OpenAPI round trip and case drafts passed")
  const quote=JSON.parse(await readFile("examples/service-behavior.json","utf8"))
  const buy={method:"POST",account:"default",target:"/services/v1/sales/quote?tag=sale&filter[price][gte]=5",
    body:{order:{qty:3,item:"p4"},details:true},headers:[["X-Client-Locale","en"]],timeline:{turn:1,actor:"slow"}}
  const retry=await tool(reader,"preview",{expected:6,project:quote,sample:buy,versus:{...buy,timeline:{turn:2,actor:"slow"}}})
  assert.equal(retry.decision.status,429)
  assert.equal(retry.comparison.same_status,false)
  assert.equal(retry.comparison.decision.selection.branch,"special")
  assert.equal(retry.comparison.first_byte,2)
  await tool(author,"project_create",{slot:"quotes",project:quote})
  assert.deepEqual((await tool(inspect,"project_open",{slot:"quotes"})).project,quote)
  console.log("M51D: MCP quote retry, masked branch comparison and project round trip passed")
  const store=JSON.parse(await readFile("examples/service-data.json","utf8"))
  await tool(author,"project_create",{slot:"newshop",starter:"store"})
  assert.deepEqual((await tool(inspect,"project_open",{slot:"newshop"})).project,store)
  const drained=await tool(writer,"drain",{expected:6})
  const dbDraft=await tool(inspect,"preview",{expected:drained.revision,project:store})
  assert.equal(dbDraft.generated_routes.shop.length,15)
  const liveDb=await tool(author,"activate",{expected:drained.revision,project:store,reviewed:dbDraft.review})
  assert.equal(liveDb.storage,"persistent")
  const dataScope={service:"shop",tenant:"default",run:"mcp"}
  const dataCall={expected:liveDb.revision,request:{...dataScope,actor:"main",method:"POST",path:"/api/products",
    body:{sku:"QA",name:"Yellow pin",stock:4,price:150},idempotency_key:"first"}}
  await assert.rejects(inspect.callTool({name:"service_data_call",arguments:dataCall}))
  const trial=await tool(author,"data_call",{...dataCall,request:{...dataCall.request,preview:true}})
  assert.equal(trial.status,201)
  assert.equal((await tool(inspect,"data_status",dataScope)).events,0)
  const saved=await tool(author,"data_call",dataCall)
  assert.deepEqual(saved,trial)
  const record=await fetch(info.data+"/services/v1/shop/api/products/"+saved.body.id,
    {headers:{Authorization:"Bearer "+keys.test,"X-Mock-Run":"mcp"},redirect:"error"})
  assert.equal(record.status,200)
  assert.deepEqual(await record.json(),saved.body)
  assert.equal(record.headers.get("etag"),saved.etag)
  const counts=await tool(inspect,"data_status",dataScope)
  assert.equal(counts.counts.products,4)
  assert.equal(counts.events,1)
  assert.equal(counts.receipts,1)
  const reset={expected:liveDb.revision,request:{...dataScope,command:"reset",expected:counts.version}}
  assert.equal((await tool(author,"data_manage",reset)).counts.products,3)
  assert((await tool(author,"data_manage",reset,true)).error)
  console.log("M52: MCP transaction preview, HTTP readback, stored receipt, scoped reset and stale denial passed")
  const baseStatus=await tool(inspect,"data_status",dataScope)
  const planJob={expected:liveDb.revision,request:{...dataScope,version:baseStatus.version,
    task:{op:"job",id:"smoke",kind:"invoice",delay_ms:0}}}
  const reviewJob=await tool(author,"data_maintain",planJob)
  assert.equal(reviewJob.applied,false)
  assert.equal((await tool(inspect,"data_status",dataScope)).jobs.smoke,undefined)
  await tool(author,"data_maintain",{...planJob,reviewed:reviewJob.review})
  const afterJob=await tool(inspect,"data_status",dataScope)
  assert.equal(afterJob.jobs.smoke.state,"pending")
  const seedArgs={expected:liveDb.revision,request:{...dataScope,version:afterJob.version,
    task:{op:"seed",selected:{products:["p1"]}}}}
  const seedCheck=await tool(author,"data_export",seedArgs)
  assert(!seedCheck.export)
  const exported=await tool(author,"data_export",{...seedArgs,reviewed:seedCheck.review})
  assert.equal(exported.export.seeds.default.products.length,1)
  assert.equal(exported.export.seeds.default.products[0].cost,undefined)
  await assert.rejects(inspect.callTool({name:"service_data_export",arguments:seedArgs}))
  const model=structuredClone(store.services[0].database)
  model.version=2
  model.collections.products.indexes=["price"]
  const migration={expected:liveDb.revision,request:{service:"shop",database:model,edits:[]}}
  const steps=await tool(author,"data_migrate",migration)
  assert.equal(steps.from,1)
  const final=await tool(author,"data_migrate",{...migration,reviewed:steps.review})
  assert.equal(final.applied,true)
  assert.equal((await tool(inspect,"data_status",dataScope)).schema_version,2)
  console.log("M52B: MCP job review, export approval, visibility and schema upgrade passed")
  const operator=(command,values={})=>JSON.parse(execFileSync(exe,
    ["api",ready,"POST","/control/v1/service-operators","-"],{input:JSON.stringify({command,...values})}))
  const policyBefore=operator("status")
  const grantReview=operator("grant",{expected:policyBefore.revision,name:"reviewer",
    scopes:["read","draft","test","activate"],calls:30,ttl_seconds:90,review:true})
  const delegated=await connect(false,false,false,"reviewer")
  const offered=(await delegated.listTools()).tools.map(row=>row.name)
  assert(offered.includes("service_activate") && !offered.includes("service_project_read") && !offered.includes("service_revoke"))
  await assert.rejects(delegated.callTool({name:"service_openapi_export",arguments:{service:"sales",project:quote}}))
  assert.deepEqual((await tool(delegated,"client_history")).entries,[])
  assert.equal((await tool(delegated,"client_preview",localRequest)).target,sample.target)
  await assert.rejects(delegated.callTool({name:"service_client_result",arguments:{id:transfer.id}}))
  await tool(author,"client_clear")
  assert.equal((await tool(author,"client_result",{id:transfer.id},true)).error.code,"client_result_missing")
  console.log("M54: CLI and MCP preview, wire results, granted operations, denial and history isolation passed")
  const service=(await tool(delegated,"templates",{name:"pricing"})).project
  assert.deepEqual(service,quote)
  const prior=await tool(writer,"drain",{expected:final.revision})
  const draftRequest={expected:prior.revision,project:service}
  const proposed=await tool(delegated,"preview",draftRequest)
  const cli=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/services","-"],{
    input:JSON.stringify({action:"preview",...draftRequest})}))
  assert.equal(cli.review,proposed.review)
  assert.deepEqual(cli.project,proposed.project)
  const selected={...draftRequest,reviewed:proposed.review}
  assert.equal((await tool(delegated,"activate",selected,true)).error.code,"review_action_first")
  const pendingDecision=operator("status")
  assert(pendingDecision.revision>grantReview.revision)
  operator("approve",{expected:pendingDecision.revision,name:"reviewer",digest:pendingDecision.grants[0].pending.digest})
  const activeQuote=await tool(delegated,"activate",selected)
  assert.deepEqual(activeQuote.active,cli.project)
  const order=await fetch(info.data+"/services/v1/sales/quote?tag=sale&filter[price][gte]=5",
    {method:"POST",headers:{Authorization:"Bearer "+keys.test,"Content-Type":"application/json",
    "X-Client-Locale":"en"},body:JSON.stringify({order:{item:"p123",qty:3},details:true})})
  assert.deepEqual(await order.json(),{discount:20,item:"p123",quantity:3})
  const complete=operator("status")
  const revoked=operator("revoke",{expected:complete.revision,name:"reviewer"})
  assert.equal((await tool(delegated,"status",{},true)).error.code,"operator_denied")
  operator("grant",{expected:revoked.revision,name:"reviewer",scopes:["read"],calls:1,ttl_seconds:90,review:false})
  assert.equal((await tool(delegated,"status",{},true)).error.code,"operator_denied")
  const last=(await tool(writer,"restore",{expected:activeQuote.revision}))
  assert.equal(last.active,null)
  console.log("M52A: named delegate tool list, owner approval, CLI and HTTP parity, revocation, stale operator and restore passed")
  if(last.websocket){
    const spec=JSON.parse(await readFile("examples/service-sockets.json","utf8"))
    const preview=await tool(reader,"preview",{expected:last.revision,project:spec})
    const started=await tool(writer,"activate",{expected:last.revision,project:spec,reviewed:preview.review})
    await tool(author,"project_create",{slot:"notifications",project:spec})
    assert.deepEqual((await tool(inspect,"project_open",{slot:"notifications"})).project,spec)
    const url=new URL(info.data)
    assert.equal(url.hostname,"127.0.0.1")
    const socket=createConnection({port:Number(url.port),host:url.hostname})
    const chunks=socket[Symbol.asyncIterator]()
    let pending=Buffer.alloc(0)
    const more=async()=>{
      const part=await chunks.next()
      if(part.done)throw Error("socket ended")
      pending=Buffer.concat([pending,part.value])
    }
    const jsonFrame=async()=>{
      while(pending.length<4)await more()
      const extended=pending[1]===126
      const n=extended?pending.readUInt16BE(2):pending[1], start=extended?4:2
      while(pending.length<start+n)await more()
      const result=JSON.parse(pending.subarray(start,start+n).toString())
      pending=pending.subarray(start+n)
      return result
    }
    try{
      await once(socket,"connect")
      socket.setTimeout(4000,()=>socket.destroy())
      socket.write(["GET /services/v1/updates/events HTTP/1.1","Host: "+url.host,"Upgrade: websocket","Connection: Upgrade",
        "Sec-WebSocket-Version: 13","Sec-WebSocket-Protocol: shop-v1","Sec-WebSocket-Key: "+randomBytes(16).toString("base64"),
        "Authorization: Bearer "+keys.test,"",""].join("\r\n"))
      while(!pending.includes("\r\n\r\n"))await more()
      assert(pending.toString().startsWith("HTTP/1.1 101"))
      pending=pending.subarray(pending.indexOf("\r\n\r\n")+4)
      const hello=await jsonFrame()
      assert.equal(hello.type,"connected")
      const push=async request=>tool(author,"socket_control",{expected:started.revision,request})
      const msg=await push({op:"send",service:"updates",session:hello.session,event:"ready",data:1,delivery:{hold:true}})
      assert.equal((await tool(inspect,"socket_status")).sessions[0].queued[0].id,msg.id)
      await push({op:"release",session:hello.session,id:msg.id,data:2})
      const delivered=await jsonFrame()
      assert.equal(delivered.data,2)
      assert.equal(delivered.id,msg.id)
      const ws={protocol:"shop-v1",request:{method:"GET",url:"/services/v1/updates/events"}}
      assert.equal((await tool(inspect,"client_ws_preview",ws)).protocol,ws.protocol)
      const connection=await tool(author,"client_ws_open",ws)
      const channel={id:connection.id}
      await pollTool("client_ws_state",channel,r=>r.messages.length>0)
      await tool(author,"client_ws_send",{...channel,text:"hello"})
      await pollTool("client_ws_state",{...channel,direction:"in",filter:"welcome"},r=>r.messages.length===1)
      assert((await tool(author,"client_ws_assert",{...channel,contains:"welcome"})).passed)
      await tool(author,"client_ws_close",channel)
      await pollTool("client_ws_state",channel,r=>r.state==="closed")
      await push({op:"drain",service:"updates"})
      console.log("M53: MCP held and replaced a live WebSocket event, verified by independent raw reader")
    }finally{socket.destroy()}
  }
  {
    const state=await tool(reader,"status")
    const source=JSON.parse(await readFile("examples/service-data.json","utf8"))
    const built=await tool(inspect,"flow_scaffold",{project:source,service:"shop",expected:state.revision})
    assert.equal(built.routes.length,15)
    const flow=JSON.parse(await readFile("examples/service-flow.json","utf8"))
    const prepared=await tool(inspect,"flow_edit",{expected:state.revision,project:flow,service:"shop",edits:[
      {op:"put",function:"pricing",node:"offer",value:{kind:"return",value:10}},
      {op:"put",function:"pricing",node:"delay",value:{kind:"wait",ms:1000,next:"match"}}]})
    assert(prepared.changes.some(v=>v.field==="pricing.nodes.offer"))
    const args={expected:state.revision,project:prepared.project,service:"shop",sample:{
      method:"POST",path:"/api/orders",tenant:"default",actor:"buyer",
      body:{items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}}}
    const paused=await tool(inspect,"flow_debug",{...args,controls:{breakpoints:["checkout.save"]}})
    assert.equal(paused.paused.variables.total,1260)
    const completed=await tool(inspect,"flow_debug",args)
    assert.equal(completed.committed,false)
    await assert.rejects(inspect.callTool({name:"service_flow_cancel",arguments:{expected:state.revision,id:1}}))
    const cleared=state.active?await tool(writer,"drain",{expected:state.revision}):state
    const draft={project:prepared.project,expected:cleared.revision}
    const review=await tool(reader,"preview",draft)
    const active=await tool(writer,"activate",{...draft,reviewed:review.review})
    const script=JSON.parse(await readFile("examples/discount-script.json","utf8"))
    const expected=active.revision
    const permissions=(await author.listTools()).tools.map(t=>t.name)
    assert(permissions.includes("service_script_review") && !permissions.includes("service_script_decide"))
    assert(!available.includes("service_script_review") && available.includes("service_script_status"))
    const proposed=await tool(author,"script_review",{script,expected})
    const command={expected,id:script.id,reviewed:proposed.digest}
    const context={value:1120,rows:[{table:"products",id:"p1",data:{price:500}}]}
    assert.equal((await tool(author,"script_test",{...command,context},true)).error.code,"script_revision")
    await assert.rejects(author.callTool({name:"service_script_decide",arguments:{...command,mode:"live"}}))
    assert.equal((await tool(inspect,"script_status")).pending[0].script,undefined)
    const host=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/service-scripts","-"],
      {input:JSON.stringify({action:"script_decide",...command,mode:"fixture"})}))
    assert(!host.approved[0].live)
    const pending=await tool(author,"script_test",{...command,context,delay_ms:2000})
    assert.equal((await tool(author,"script_cancel",{job:pending.job})).state,"cancelled")
    const job=await tool(author,"script_test",{...command,context})
    const done=await pollTool("script_result",{job:job.job},v=>v.state!=="pending")
    assert.equal(done.output.value,840)
    assert.equal((await tool(inspect,"script_export",{id:script.id})).enabled,false)
    assert.equal((await tool(author,"script_revoke",{id:script.id,expected:0},true)).error.code,"script_revision")
    await tool(author,"script_revoke",{id:script.id,expected})
    assert.equal((await tool(author,"script_test",{...command,context},true)).error.code,"script_revision")
    console.log("M55B: MCP requested a linted discount, host limited it to fixtures, cancellation and revocation passed")
    const live=run=>fetch(info.data+"/services/v1/shop/api/orders",{method:"POST",headers:{
      Authorization:"Bearer "+keys.test,"Content-Type":"application/json","X-Mock-Run":run},body:JSON.stringify(args.sample.body)})
    const interrupted=live("abort")
    const open=await pollTool("flow_status",{},v=>v.pending.length>0)
    await tool(author,"flow_cancel",{expected:active.revision,id:open.pending[0].id})
    assert.equal((await interrupted).status,409)
    const answer=await live("compare")
    assert.equal(answer.status,201)
    assert.deepEqual(await answer.json(),completed.answer.body)
    console.log("M54D: MCP generated database flows, edited a function, paused, cancelled and matched a separate HTTP client")
  }
  if(last.websocket){
    const state=await tool(reader,"status")
    const next=await tool(writer,"drain",{expected:state.revision})
    const journey=JSON.parse(await readFile("examples/service-journey.json","utf8"))
    const preview=await tool(reader,"preview",{expected:next.revision,project:journey})
    const started=await tool(writer,"activate",{expected:next.revision,project:journey,reviewed:preview.review})
    const expected=started.revision
    const draft={project:journey.id,run:"bad",actor:"ada",tenant:"default",fault:"chat",
      order:{items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}}
    await assert.rejects(inspect.callTool({name:"service_journey_begin",arguments:{expected,request:draft}}))
    assert.equal((await tool(author,"journey_begin",{expected:0,request:draft},true)).error.code,"journey_conflict")
    await tool(author,"journey_begin",{expected,request:draft})
    const bad=await tool(author,"journey_execute",{expected,run:"bad"})
    assert.deepEqual(bad.pending,["chat"])
    await tool(author,"journey_fork",{expected,run:"bad",target:"retry",fault:""})
    const fresh=await tool(author,"journey_execute",{expected,run:"retry"})
    assert.equal(fresh.total_cents,1120)
    assert(fresh.passed&&fresh.message.includes(fresh.event_id))
    assert.deepEqual((await tool(inspect,"journey_status",{run:"retry"})).timeline,fresh.timeline)
    assert(!(await tool(inspect,"journey_compare",{first:"bad",second:"retry"})).same_effects)
    await tool(author,"journey_control",{expected,request:{op:"reconcile",run:"bad"}})
    const repaired=await tool(author,"journey_execute",{expected,run:"bad"})
    assert(repaired.passed&&repaired.event_id===bad.event_id)
    assert((await tool(inspect,"journey_compare",{first:"bad",second:"retry"})).same_effects)
    console.log("M55: MCP buyer, HTTP commit, socket receipt, failed model, fork, comparison and recovery passed")
  }
  {
    const before=await tool(reader,"status")
    const prior=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-jobs.json","utf8"))
    const draft={expected:prior.revision,project}
    const preview=await tool(reader,"preview",draft)
    const active=await tool(writer,"activate",{...draft,reviewed:preview.review})
    const scope={service:"shop",tenant:"default",run:"testjob"}
    const initial=await tool(inspect,"job_status",{scope})
    const paused=await tool(author,"job_clock",{change:{expected:initial.clock.revision,id:"pause-jobs",op:"pause"}})
    assert(paused.paused)
    const nextTick=await tool(author,"job_clock",{change:{expected:paused.revision,id:"advance-jobs",op:"advance",ms:25}})
    assert.equal(nextTick.now_ms,paused.now_ms+25)
    const command={scope,version:initial.version,expected:active.revision,task:{op:"enqueue",kind:"invoice",id:"example",timing:{duration_ms:5000}}}
    await assert.rejects(inspect.callTool({name:"service_job_command",arguments:command}))
    await tool(author,"job_command",command)
    const progress=await tool(inspect,"job_status",{scope})
    assert.equal(progress.jobs[0].state,"running")
    assert((await tool(author,"job_command",command,true)).error)
    await tool(author,"job_command",{scope,version:progress.version,expected:active.revision,task:{op:"cancel",id:"example"}})
    const replay=await tool(author,"job_replay",{scope,id:"example"})
    assert(!replay.sent&&replay.job.state==="cancelled")
    const response=await fetch(info.data+"/services/v1/shop/_jobs/example",{headers:{Authorization:"Bearer "+keys.test,"X-Mock-Run":"testjob"}})
    assert.equal((await response.json()).job.state,"cancelled")
    await tool(author,"job_clock",{change:{expected:nextTick.revision,id:"resume-jobs",op:"resume"}})
    console.log("M55A: MCP queue, stale refusal, poll, cancel, inert replay and wire readback passed")
  }
  if(last.websocket){
    const initial=await tool(inspect,"status")
    const empty=initial.active?await tool(writer,"drain",{expected:initial.revision}):initial
    const config=JSON.parse(await readFile("examples/service-socketio.json"))
    const args={expected:empty.revision,project:config}
    const staged=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:staged.review})
    const expected=live.revision
    const probe={service:"events",namespace:"root",role:"buyer",event:"echo",data:{n:1},equals:{n:1}}
    const cmd={expected,probe}
    const status=await tool(inspect,"io_status")
    assert.equal(status.protocol.engine_io,4)
    await assert.rejects(inspect.callTool({name:"service_io_client",arguments:cmd}))
    assert.equal((await tool(author,"io_client",{...cmd,expected:0},true)).error.code,"socket_io_revision")
    assert((await tool(author,"io_client",cmd)).passed)
    const headers={Authorization:"Bearer "+keys.test,"content-type":"text/plain"}
    const path=info.data+"/services/v1/events/socket.io/?EIO=4&transport=polling"
    const sid=JSON.parse((await (await fetch(path,{headers})).text()).slice(1)).sid
    const poll=async body=>{
      const response=await fetch(path+"&sid="+sid,{headers,method:body?"POST":"GET",body})
      assert.equal(response.status,200)
      return response.text()
    }
    // Engine.IO can deliver a heartbeat before or alongside the next event.
    const packets=[]
    const exchange=async body=>{
      if(body)return poll(body)
      for(let attempt=0;attempt<6&&!packets.length;attempt++){
        for(const packet of (await poll()).split("\x1e")){
          if(packet==="2")await poll("3")
          else packets.push(packet)
        }
      }
      assert(packets.length,"missing Socket.IO event after heartbeat")
      return packets.shift()
    }
    await exchange('40{"role":"buyer"}')
    assert((await exchange()).startsWith("40"))
    const readyFrame=await exchange()
    assert(readyFrame.startsWith("42"))
    assert.deepEqual(JSON.parse(readyFrame.slice(2)),["ready",{namespace:"root"},"e1"])
    const action={expected,service:"events",namespace:"root",event:"confirm",data:{sum:25}}
    const id=(await tool(author,"io_ask",{...action,sid,equals:{ok:true}})).id
    const asked=await exchange()
    assert(asked.startsWith("42"+id),JSON.stringify({id,packet:asked.slice(0,60)}))
    await exchange("43"+id+'[{"ok":true}]')
    assert((await tool(inspect,"io_status")).acknowledgments.some(v=>v.id===id&&v.state==="passed"))
    assert((await tool(author,"io_send",action)).accepted>=1)
    assert((await exchange()).includes("confirm"))
    assert.equal((await tool(author,"io_control",{expected,service:"events",op:"drain"})).engines.length,0)
    console.log("M57: MCP client, role denial, server acknowledgment predicate, polling delivery and drain passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-peers.json"))
    const args={expected:empty.revision,project}
    const preview=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:preview.review})
    const request={expected:live.revision,service:"meter"}
    assert((await tool(inspect,"peer_status")).listeners.length===0)
    await assert.rejects(inspect.callTool({name:"service_peer_start",arguments:request}))
    assert.equal((await tool(author,"peer_start",{...request,expected:0},true)).error.code,"peer_revision")
    const active=await tool(author,"peer_start",request)
    assert.equal(active.listeners[0].transport,"tcp")
    const replay={...request,packets:[{at_ms:0,hex:"002a43",expect_fields:{reading:42}}]}
    assert((await tool(author,"peer_client",replay)).passed)
    replay.packets[0].expect_fields.reading=7
    assert(!(await tool(author,"peer_client",replay)).passed)
    assert((await tool(author,"peer_stop",request)).closed)
    assert.equal((await tool(inspect,"peer_status")).listeners.length,0)
    console.log("M57A: MCP peer visibility, access, stale revision, checks and stop passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-mqtt.json"))
    const args={expected:empty.revision,project}
    const preview=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:preview.review})
    const input={service:"weather",expected:live.revision}
    const scope={...input,tenant:"default"}
    await assert.rejects(inspect.callTool({name:"service_mqtt_start",arguments:input}))
    assert.equal((await tool(author,"mqtt_start",{...input,expected:0},true)).error.code,"mqtt_revision")
    const started=await tool(author,"mqtt_start",input)
    assert.deepEqual(await tool(author,"mqtt_start",input),started)
    assert((await tool(author,"mqtt_ticket",{...scope,device:"viewer"})).port===started.brokers[0].port)
    const sample={topic:"weather/lab",text:"clear",qos:1}
    const plan={...scope,device:"panel",filter:"weather/+",steps:[{op:"publish",at_ms:0,...sample,retain:true},{op:"expect",...sample}]}
    assert((await tool(author,"mqtt_play",plan)).passed)
    plan.steps[1].text="wrong"
    assert(!(await tool(author,"mqtt_play",plan)).passed)
    assert((await tool(author,"mqtt_snapshot",scope)).snapshot)
    assert(!(await tool(author,"mqtt_purge",scope)).retained.length)
    assert.deepEqual((await tool(author,"mqtt_restore",scope)).retained,["weather/lab"])
    assert((await tool(author,"mqtt_stop",input)).closed)
    assert.equal((await tool(inspect,"mqtt_status")).brokers.length,0)
    console.log("M57B: MQTT management MCP started a broker, played assertions, restored one tenant and stopped")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-graphql.json"))
    // The earlier migration exercise retains a newer shop schema in this store.
    // Give this independent fixture its own data service instead of downgrading it.
    const config=project.services[0].config
    config.source=project.services[1].id="graph_shop"
    const report=await tool(inspect,"graphql_inspect",{expected:empty.revision,service:"catalog",config})
    assert(report.added.length>3)
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const endpoint={expected:live.revision,service:"catalog",key_id:1}
    const graph={...endpoint,request:{query:report.example}}
    assert((await tool(inspect,"graphql_status")).schemas[0].fields.includes("Product.price: Int!"))
    await assert.rejects(inspect.callTool({name:"service_graphql_run",arguments:graph}))
    assert.equal((await tool(author,"graphql_run",{...graph,expected:0},true)).error.code,"service_revision")
    const page=await tool(author,"graphql_run",graph)
    assert.equal(page.data.products.total,2)
    const order={...endpoint,request:{query:'mutation { purchase(id:"p3",quantity:1,key:"mcp_sale"){id totalCents} }'}}
    const receipt=await tool(author,"graphql_run",order)
    assert.equal(receipt.data.purchase.totalCents,900)
    assert.deepEqual(await tool(author,"graphql_run",order),receipt)
    assert.equal((await tool(author,"graphql_run",{...endpoint,request:{query:'{product(id:"p3"){stock}}'}})).data.product.stock,0)
    console.log("M57C: management MCP schema, sample, read-only denial, conflict, checkout and replay passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-grpc.json"))
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const scope={expected:live.revision,service:"station"}
    const start={...scope,key_id:1}
    const [profile]=(await tool(inspect,"grpc_status")).profiles
    assert.deepEqual(profile.contract.methods.Chat,[true,true])
    assert.equal(profile.listener,null)
    await assert.rejects(inspect.callTool({name:"service_grpc_start",arguments:start}))
    await assert.rejects(inspect.callTool({name:"service_grpc_ticket",arguments:scope}))
    assert.equal((await tool(author,"grpc_start",{...start,expected:0},true)).error.code,"grpc_revision")
    const listener=await tool(author,"grpc_start",start)
    assert.deepEqual(await tool(author,"grpc_start",start),listener)
    const login=await tool(author,"grpc_ticket",scope)
    assert.equal(login.port,listener.port)
    assert(!JSON.stringify(await tool(inspect,"grpc_status")).includes(login.ticket))
    const sample={sequence:0,sensor:"wind",readings:[-1,1]}
    const call={tag:"lab",method:"Watch",steps:[{at_ms:0,message:sample}],copies:2,deadline_ms:1500,expect:[sample,sample]}
    assert((await tool(author,"grpc_play",{...scope,call})).passed)
    assert(!(await tool(author,"grpc_play",{...scope,call:{...call,expect:[{}]}})).passed)
    assert((await tool(author,"grpc_stop",scope)).closed)
    assert.equal((await tool(inspect,"grpc_status")).profiles[0].listener,null)
    console.log("M57D: management MCP descriptors, owner checks, stale start, timed comparisons and stop passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-documents.json"))
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const docs=await tool(inspect,"documents_status")
    assert(docs.wsdl.includes("Mirror12"))
    const sample=docs.profiles[0].examples.soap11
    const req={service:"paper",expected:live.revision,key_id:1,kind:"soap11",body:sample,action_name:docs.action_name,assertions:{"/lines/1":"कफी"}}
    await assert.rejects(inspect.callTool({name:"service_documents_check",arguments:req}))
    assert.equal((await tool(author,"documents_check",{...req,expected:0},true)).error.code,"service_revision")
    const checked=await tool(author,"documents_check",req)
    assert(checked.passed&&checked.status===200&&checked.response.includes("MirrorResponse"))
    assert.deepEqual(await tool(author,"documents_check",req),checked)
    const wrong=await tool(author,"documents_check",{...req,assertions:{"/lines/1":"other"}})
    assert.deepEqual(wrong.failed,["/lines/1"])
    console.log("M57E: management MCP WSDL discovery, access, stale revision, SOAP comparison and retry passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-compat.json"))
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const scope={service:"web",expected:live.revision}
    const start={...scope,key_id:1}
    const [profile]=(await tool(inspect,"compat_status")).profiles
    assert(profile.contract.methods.includes("REPORT")&&!profile.listener)
    await assert.rejects(inspect.callTool({name:"service_compat_start",arguments:start}))
    await assert.rejects(inspect.callTool({name:"service_compat_ticket",arguments:scope}))
    assert.equal((await tool(author,"compat_start",{...start,expected:0},true)).error.code,"compat_revision")
    const listening=await tool(author,"compat_start",start)
    assert.deepEqual(await tool(author,"compat_start",start),listening)
    const ticket=await tool(author,"compat_ticket",scope)
    assert.equal(ticket.port,listening.port)
    assert(!JSON.stringify(await tool(inspect,"compat_status")).includes(ticket.ticket))
    const call={protocol:"http2",method:"REPORT",path:"/fixture",expect_status:200}
    assert((await tool(author,"compat_play",{...scope,call})).passed)
    assert(!(await tool(author,"compat_play",{...scope,call:{...call,expect_status:201}})).passed)
    assert((await tool(author,"compat_stop",scope)).closed)
    console.log("M57F: management MCP HTTPS, authority, replay, typed comparison, hidden ticket and shutdown passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-mixed.json"))
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const expected=live.revision
    const name="coordinator"
    operator("grant",{expected:operator("status").revision,name,
      scopes:["read","state"],calls:16,ttl_seconds:90,review:false})
    const delegate=await connect(false,false,false,name)
    assert.deepEqual((await tool(delegate,"templates",{name:"mixed"})).project,project)
    const run="bridge",actor="ada"
    const request={project:project.id,tenant:"default",run,actor,
      order:{items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}}
    await tool(delegate,"journey_begin",{expected,request})
    const row=await tool(delegate,"journey_execute",{expected,run})
    assert(row.passed && row.event_id && row.total_cents===1120)
    assert.equal((await tool(delegate,"journey_status",{run})).event_id,row.event_id)
    assert((await tool(delegate,"graphql_status")).schemas[0].journey_read)
    const graph={service:"receipt",key_id:1,expected,run,actor,request:{query:'{order(id:"o1"){id totalCents}}'}}
    assert(!(await delegate.listTools()).tools.some(t=>t.name==="service_graphql_run"))
    await assert.rejects(delegate.callTool({name:"service_graphql_run",arguments:graph}),e=>e.code===-32602)
    const receipt=await tool(author,"graphql_run",graph)
    assert.deepEqual(receipt.data.order,{id:"o1",totalCents:row.total_cents})
    const wire=await fetch(info.data+"/services/v1/shop/api/orders/o1",
      {headers:{Authorization:"Bearer "+keys.test,"X-Mock-Run":run,"X-Mock-Actor":actor}})
    assert.equal((await wire.json()).total_cents,receipt.data.order.totalCents)
    operator("revoke",{expected:operator("status").revision,name})
    assert.equal((await tool(delegate,"journey_status",{run},true)).error.code,"operator_denied")
    assert.equal((await tool(inspect,"journey_status",{run})).event_id,row.event_id)
    console.log("M58: delegated checkout, status, owner key boundary, receipt parity and revocation passed")
  }
  if(last.websocket){
    const before=await tool(inspect,"status")
    const empty=before.active?await tool(writer,"drain",{expected:before.revision}):before
    const project=JSON.parse(await readFile("examples/service-data.json"))
    // The recovery test has already migrated the store identity in this home.
    project.id="bookshop"
    const args={expected:empty.revision,project}
    const review=await tool(inspect,"preview",args)
    const live=await tool(writer,"activate",{...args,reviewed:review.review})
    const expected=live.revision, name="librarian"
    operator("grant",{expected:operator("status").revision,name,scopes:["export","read"],calls:16,ttl_seconds:90,review:false})
    const publisher=await connect(false,false,false,name)
    await assert.rejects(inspect.callTool({name:"service_reference_prepare",arguments:{expected}}))
    const stage=await tool(publisher,"reference_prepare",{expected})
    const id=stage.staged.id
    assert.equal((await tool(publisher,"reference_commit",{expected:0,id},true)).error.code,"service_revision")
    await tool(publisher,"reference_cancel",{expected,id})
    await tool(publisher,"reference_prepare",{expected})
    const edition=await tool(publisher,"reference_commit",{expected,id})
    assert.deepEqual(await tool(publisher,"reference_status"),edition)
    const cliResult=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/services","-"],{
      input:JSON.stringify({action:"reference_read",id,format:"openapi"})}))
    assert.deepEqual(await tool(publisher,"reference_read",{id,format:"openapi"}),cliResult)
    const request={operation:"shop.data.orders.create",body:{items:[{id:"p1",quantity:1}]}}
    await assert.rejects(publisher.callTool({name:"service_reference_try",arguments:{expected,id,request}}))
    const check=await tool(author,"reference_try",{expected,id,request})
    assert.equal(check.response.body.total_cents,500)
    assert(!check.committed)
    const spec={expected,reference:id,notes:{[request.operation]:"Review stock before commit."}}
    await assert.rejects(inspect.callTool({name:"service_handoff_prepare",arguments:spec}))
    assert.equal((await tool(publisher,"handoff_prepare",{...spec,expected:0},true)).error.code,"service_revision")
    const pkg=(await tool(publisher,"handoff_prepare",spec)).staged
    await tool(publisher,"handoff_cancel",{expected,id:pkg.id})
    assert.equal((await tool(publisher,"handoff_prepare",spec)).staged.id,pkg.id)
    const select={expected,id:pkg.id}
    const final=await tool(publisher,"handoff_commit",select)
    assert.deepEqual(await tool(publisher,"handoff_commit",select),final)
    assert.equal(final.current.annotations,1)
    const read={id:pkg.id,format:"types"}
    const schema=await tool(publisher,"handoff_read",read)
    assert(schema.text.includes(request.operation))
    const copy=JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/services","-"],{
      input:JSON.stringify({action:"handoff_read",...read})}))
    assert.deepEqual(copy,schema)
    operator("revoke",{expected:operator("status").revision,name})
    assert.equal((await tool(publisher,"handoff_read",read,true)).error.code,"operator_denied")
    console.log("M60: MCP scoped handoff, revision conflict, resume, receipt replay, CLI type parity and revocation passed")
    assert.equal((await tool(publisher,"reference_read",{id,format:"html"},true)).error.code,"operator_denied")
    console.log("M59: MCP staged generation, cancellation, CLI export parity, test-scope denial and revocation passed")
  }
  if(last.websocket){
    const state=await tool(inspect,"status")
    const name="archivist"
    const before=await tool(inspect,"git_status")
    assert(!before.initialized)
    await tool(author,"git_init",{root:before.root})
    operator("grant",{expected:operator("status").revision,name,scopes:["git"],calls:24,ttl_seconds:120,review:false})
    const archivist=await connect(false,false,false,name)
    const view=await tool(archivist,"git_plan",{options:{expected:state.revision,seeds:true}})
    const plan=view.plan,paths=view.paths.map(v=>v.path)
    assert(paths.includes("design/services/shop.json"))
    assert(JSON.parse((await tool(archivist,"git_file",{plan,path:"design/project.json",before:false})).text).id==="bookshop")
    const {stage}=await tool(archivist,"git_stage",{plan,paths,message:"Review shop design"})
    assert(stage.complete)
    const args={review:stage.review}
    assert.equal((await tool(archivist,"git_commit",args,true)).error.code,"review_action_first")
    const desk=operator("status")
    const pending=desk.grants.find(g=>g.name===name).pending
    assert.equal(pending.operation.review,stage.review)
    operator("approve",{expected:desk.revision,name,digest:pending.digest})
    const receipt=await tool(archivist,"git_commit",args)
    assert.deepEqual(operator("owner",{operation:{action:"git_status"}}).receipt,receipt)
    assert.equal(receipt.tree,stage.tree)
    operator("revoke",{expected:operator("status").revision,name})
    assert.equal((await tool(archivist,"git_status",{},true)).error.code,"operator_denied")
    console.log("M61: delegated plan, staged files, required host decision, receipt parity and revocation passed")
  }
  console.log("M50: independent MCP client verified read and write tools, wire parity and instance pin")
} finally {
  await Promise.allSettled(clients.map(c=>c.close()))
  peer.closeAllConnections()
  peer.close()
  lines.close()
  server.kill("SIGTERM")
  await closed
  await rm(temp,{recursive:true,force:true})
}
