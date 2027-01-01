/** Exercise the installed independent TypeScript client over both transports. */
import {Client,StreamableHTTPClientTransport} from "@modelcontextprotocol/client"
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio"
import {readFile} from "node:fs/promises"
import {spawn} from "node:child_process"
import {createInterface} from "node:readline"
import {once} from "node:events"
import {resolve} from "node:path"
import assert from "node:assert/strict"
const exe=resolve(process.argv[2])
const current="2026-07-28", legacy="2025-11-25"
const server=spawn(exe,["serve"],{stdio:["ignore","pipe","inherit"]})
const closed=once(server,"exit")
const lines=createInterface(server.stdout)
const log=[]
const safe=e=>String(e?.message??e).replace(/mock-[a-z]+-[a-z0-9]+/g,"<credential>").slice(0,300)
try{
  const [line]=await Promise.race([once(lines,"line"),closed.then(()=>{throw Error("startup failed")})])
  const {data,control,credentials}=JSON.parse(line)
  const {test,owner}=JSON.parse(await readFile(credentials,"utf8"))
  const post=async(path,body)=>{
    const r=await fetch(control+"/control/v1/"+path,{method:"POST",headers:{Authorization:"Bearer "+owner,"Content-Type":"application/json"},
      body:JSON.stringify(body),redirect:"error",signal:AbortSignal.timeout(5000)})
    assert.equal(r.status,200)
    return r.json()
  }
  const read=async name=>JSON.parse(await readFile("examples/"+name+".json","utf8"))
  await post("toolbox",{action:"install",expected:0,inventory:await read("toolbox")})
  await post("projects",{action:"open",key:{key_id:1,run:"demo"},fixture:await read("project")})
  await post("mcp",{action:"configure",expected:0,config:await read("mcp")})
  for(const version of [current,legacy]){
    for(const type of ["stdio","http"]){
      const c=new Client({name:"fixture-client",version:"1.0.0"},{supportedProtocolVersions:[version],versionNegotiation:{mode:version===legacy?'legacy':{pin:version}},capabilities:{},logger:{}})
      const tx=type==="stdio"?new StdioClientTransport({command:exe,args:["mcp","--stdio","--revision",version,"--sample"],env:{PATH:"/usr/bin:/bin"},stderr:"inherit"}):
         new StreamableHTTPClientTransport(new URL(data+"/mcp"),{requestInit:{headers:{Authorization:"Bearer "+test,"x-mock-run":"demo","x-mock-actor":"developer"}}})
      try{
        const errs=[]
        c.onerror=e=>{errs.push(safe(e))}
        await c.connect(tx)
        assert.equal(c.getNegotiatedProtocolVersion(),version)
        assert.equal(c.getServerVersion().name,"antigem-mock")
        assert(c.getServerCapabilities().tools)
        const seen=[]
        let cursor
        do{
          const part=await c.listTools(cursor?{cursor}:{})
          seen.push(...part.tools.map(t=>t.name))
          cursor=part.nextCursor
        }while(cursor)
        assert(!seen.some(name=>name.startsWith("service_")))
        assert(seen.includes("read_note")&&!seen.includes("file_issue"))
        const result=await c.callTool({name:"read_note",arguments:{id:12}})
        assert.equal(result.structuredContent.text,"First note")
        assert(!result.isError)
        const progress=[]
        const hosted=await c.callTool({name:"search",arguments:{query:"book"}},{onprogress:e=>progress.push(e.progress)})
        assert.equal(hosted.structuredContent.title,"Result for book")
        assert.deepEqual(progress,[1,2])
        const files=await c.listResources()
        const resources=files.resources.map(v=>v.uri)
        let page=files.nextCursor
        while(page){
          const more=await c.listResources({cursor:page})
          resources.push(...more.resources.map(v=>v.uri))
          page=more.nextCursor
        }
        assert(!resources.some(uri=>uri.startsWith("antigem://operator/")))
        assert.equal(resources.length,5)
        assert.equal(new Set(resources).size,5)
        assert.equal(resources[0],"mock://guide/start")
        assert.equal((await c.listResourceTemplates()).resourceTemplates.length,1)
        assert((await c.readResource({uri:"mock://project/src/price.ts"})).contents[0].text.includes("a - b"))
        assert.equal((await c.readResource({uri:"mock://project/badge.bin"})).contents[0].blob,"AP+lBAwA")
        assert((await c.listPrompts()).prompts.length===2)
        assert((await c.getPrompt({name:"review",arguments:{topic:"parcel"}})).messages[0].content.text.includes("parcel"))
        if(version===current){
          const sub=await c.listen({toolsListChanged:true})
          await sub.close()
        }else{
          await c.ping()
          await c.subscribeResource({uri:"mock://project/src/price.ts"})
          await c.unsubscribeResource({uri:"mock://project/src/price.ts"})
        }
        assert.deepEqual(errs,[])
        log.push(type+" "+version)
      }catch(e){
        console.error(type,version,safe(e))
        throw Error("MCP client assertion failed")
      }finally{await c.close()}
    }
  }
  console.log("M31 SDK 2.6.0: discovery, pagination, tools, progress, templates, text, binary, subscriptions and prompts passed for "+log.join(", "))
}finally{
  if(server.exitCode===null){server.kill("SIGTERM");await closed}
  lines.close()
}
