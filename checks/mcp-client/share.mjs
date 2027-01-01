/** S13. A scripted assistant has no GitHub account and sees only broker metadata. */
import {Client} from "@modelcontextprotocol/client"
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio"
import {spawn,execFileSync} from "node:child_process"
import {createInterface} from "node:readline"
import {once} from "node:events"
import {join,resolve} from "node:path"
import {mkdtemp,readFile,rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import assert from "node:assert/strict"

export async function session(work){
  const exe=resolve(process.argv[2])
  const temp=await mkdtemp(join(tmpdir(),"share-"))
  const clients=[],children=[]
  async function start(bin,args){
    const proc=spawn(bin,args,{stdio:["pipe","pipe","inherit"]})
    const lines=createInterface(proc.stdout)
    const first=once(lines,"line"),done=once(proc,"exit")
    children.push({proc,lines,done})
    return JSON.parse((await Promise.race([first,done.then(()=>{throw Error("instance failed")})]))[0])
  }
  try{
    const host=await start("python3",["-B","checks/github_fixture.py",temp])
    const ready=join(temp,"instance.json")
    const root=await mkdtemp(join(temp,"repo-"))
    const slots=await mkdtemp(join(temp,"slots-"))
    const info=await start(exe,["serve","--services","--service-root",slots,"--service-git",root,"--github-broker",host.profile,
      "--service-storage","seeded","--ready",ready])
    const api=(path,body)=>JSON.parse(execFileSync(exe,["api",ready,"POST","/control/v1/"+path,"-"],{input:JSON.stringify(body)}))
    const hostCommand=(command,params={})=>api("service-operators",{command,...params})
    const owner=(action,args={})=>hostCommand("owner",{operation:{action,...args}})
    const admin=(command,params)=>hostCommand(command,{expected:hostCommand("status").revision,...params})
    async function connect(name,opts=["--projects","--write","--sync"]){
      const c=new Client({name:"scripted-assistant",version:"1.0.0"},{supportedProtocolVersions:["2025-11-25"],
        versionNegotiation:{mode:"legacy"},capabilities:{},logger:{}})
      clients.push(c)
      await c.connect(new StdioClientTransport({command:exe,args:["mcp","--operator",ready,...(name?["--delegate",name]:opts)],
        env:{PATH:"/usr/bin:/bin",ANTIGEM_NO_UPDATE:"1"},stderr:"inherit"}))
      assert.equal(c.getServerVersion().name,"antigem-service-operator")
      return c
    }
    const grant=(name,scopes,extra={})=>admin("grant",{name,scopes,calls:80,ttl_seconds:180,review:false,...extra})
    async function tool(c,name,args={},error){
      const out=await c.callTool({name:"service_"+name,arguments:args})
      const value=out.structuredContent
      assert.deepEqual(value,JSON.parse(out.content[0].text))
      assert.equal(out.isError?value.error.code:undefined,error,name)
      return value
    }
    const approve=(name,action,args)=>{
      const desk=hostCommand("status")
      const p=desk.grants.find(row=>row.name===name).pending
      assert.deepEqual(p.operation,{action,...args})
      hostCommand("approve",{expected:desk.revision,name,digest:p.digest})
    }
    await work({exe,info,slots,root,temp,ready,host,api,hostCommand,owner,admin,grant,connect,tool,approve})
  }finally{
    await Promise.allSettled(clients.map(c=>c.close()))
    for(const {proc,lines,done} of children.reverse()){
      lines.close()
      if(proc.exitCode===null)proc.kill("SIGTERM")
      await done
    }
    await rm(temp,{recursive:true,force:true})
  }
}

export async function share({info,root,host,api,owner,admin,grant,connect,tool,approve}){
  grant("designer",["read","draft","test","activate","export","state","git"])
  const a=await connect("designer")
  const act=(action,args={},code)=>tool(a,action,args,code)
  assert(!(await a.listTools()).tools.some(v=>v.name.startsWith("service_sync_")))
  assert.equal((await act("status")).active,null)
  await act("project_create",{slot:"shop"})
  const project=(await act("project_open",{slot:"shop"})).project
  assert.deepEqual(project,JSON.parse(await readFile("examples/services.json")))
  assert((await act("project_validate",{slot:"shop"})).passed)
  const sample={method:"GET",target:"/services/v1/inventory/items/p2?region=north",account:"default"}
  const draft=await act("preview",{expected:0,project,sample})
  const human=api("services",{action:"preview",expected:0,project,sample})
  assert.equal(draft.review,human.review)
  assert.deepEqual(draft.response,human.response)
  const live=await act("activate",{expected:0,project,reviewed:draft.review})
  const keys=JSON.parse(await readFile(info.credentials))
  const observed=await fetch(info.data+sample.target,{headers:{Authorization:"Bearer "+keys.test},redirect:"error"})
  assert.equal(Buffer.from(await observed.arrayBuffer()).toString("base64"),human.response.base64)
  const expected=live.revision
  const {staged}=await act("reference_prepare",{expected})
  await act("reference_commit",{expected,id:staged.id})
  const page=await act("reference_read",{id:staged.id,format:"openapi"})
  const status=owner("git_status")
  owner("git_init",{root:status.root})
  const q=await act("git_plan",{options:{expected,slot:"shop"}})
  assert.equal(q.paths.find(row=>row.path==="docs/openapi.json").after,page.sha256)
  const {stage}=await act("git_stage",{plan:q.plan,paths:q.paths.map(p=>p.path),message:"First local inventory"})
  const reviewed={review:stage.review}
  await act("git_commit",reviewed,"review_action_first")
  approve("designer","git_commit",reviewed)
  const saved=await act("git_commit",reviewed)
  await assert.rejects(a.callTool({name:"service_sync_apply",arguments:{review:stage.review}}))
  const destination={repository:host.repository,branch:"main"}
  owner("sync_select",destination)
  grant("sender",["sync"])
  const b=await connect("sender")
  const send=(action,args={},error)=>tool(b,"sync_"+action,args,error)
  const state=await send("fetch")
  assert.equal(state.observed.relation,"new_branch")
  const plan=await send("prepare",{fetch:state.observed.fetch,direction:"push"})
  assert.equal(plan.pending.local,saved.commit)
  assert.equal(plan.pending.repository,host.repository)
  const confirm={review:plan.pending.review}
  await send("apply",confirm,"review_action_first")
  assert.equal(execFileSync("/usr/bin/git",["-C",root,"rev-parse","HEAD"],{encoding:"utf8"}).trim(),saved.commit)
  assert.equal(owner("sync_status").observed.remote,"")
  approve("sender","sync_apply",confirm)
  const receipt=await send("apply",confirm)
  assert.equal(receipt.tip,saved.commit)
  assert(receipt.confirmed)
  assert.deepEqual(owner("sync_status").receipt,receipt)
  admin("revoke",{name:"sender"})
  await send("status",{},"operator_denied")
  assert(owner("sync_disconnect").revoked)
  console.log("M62: S13 scripted MCP project, draft, tests, wire parity, reference, Git, unauthorized push denial, exact owner approval and revocation passed")
}
if(import.meta.url.endsWith("/"+process.argv[1].split("/").pop()))await session(share)
