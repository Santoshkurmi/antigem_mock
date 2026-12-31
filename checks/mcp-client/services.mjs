/** Management tools are separate from the synthetic MCP peer. */
import {Client} from "@modelcontextprotocol/client"
import {StdioClientTransport} from "@modelcontextprotocol/client/stdio"
import {spawn} from "node:child_process"
import {mkdtemp, readFile, rm, writeFile} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join, resolve} from "node:path"
import {createInterface} from "node:readline"
import {once} from "node:events"
import assert from "node:assert/strict"

const exe = resolve(process.argv[2])
const temp = await mkdtemp(join(tmpdir(), "service-operator-"))
const ready = join(temp, "instance.json")
const server = spawn(exe, ["serve", "--services", "--ready", ready], {stdio:["ignore","pipe","inherit"]})
const lines = createInterface(server.stdout)
const closed = once(server,"exit")
const version = "2025-11-25"
const project = JSON.parse(await readFile("examples/services.json", "utf8"))
const sample = {method:"GET", target:"/services/v1/inventory/items/p1?region=north", account:"default"}
const clients = []
async function connect(write) {
  const c = new Client({name:"independent-operator",version:"1.0.0"}, {
    supportedProtocolVersions:[version], versionNegotiation:{mode:"legacy"},capabilities:{},logger:{}
  })
  clients.push(c)
  await c.connect(new StdioClientTransport({command:exe,
    args:["mcp","--operator",ready,...write?["--write"]:[]],
    env:{PATH:"/usr/bin:/bin",ANTIGEM_NO_UPDATE:"1"}, stderr:"inherit"}))
  assert.equal(c.getNegotiatedProtocolVersion(),version)
  assert.equal(c.getServerVersion().name,"antigem-service-operator")
  return c
}
async function tool(c, name, args={}, fails=false) {
  const r = await c.callTool({name:"service_"+name,arguments:args})
  assert.equal(Boolean(r.isError), fails, name)
  assert.deepEqual(r.structuredContent,JSON.parse(r.content[0].text))
  return r.structuredContent
}
try {
  const [line] = await Promise.race([once(lines,"line"),closed.then(()=>{throw Error("startup failed")})])
  const info = JSON.parse(line)
  const reader = await connect(false), writer = await connect(true)
  assert.deepEqual((await reader.listTools()).tools.map(t=>t.name),["service_status","service_import","service_preview"])
  assert.equal((await writer.listTools()).tools.length,6)
  await assert.rejects(reader.callTool({name:"service_activate",arguments:{}}))
  await assert.rejects(reader.callTool({name:"service_status",arguments:{action:"drain",expected:0}}))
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
  assert.equal((await tool(writer,"drain",{expected:1})).active,null)
  assert.deepEqual((await tool(writer,"restore",{expected:2})).active,active.active)
  const path = await readFile(ready)
  await writeFile(ready,JSON.stringify({...info,instance:"instance-different"}))
  assert.equal((await tool(reader,"status",{},true)).error.code,"operator_unavailable")
  await writeFile(ready,path)
  assert.equal((await tool(reader,"status")).revision,3)
  console.log("M50: independent MCP client verified read and write tools, wire parity and instance pin")
} finally {
  await Promise.allSettled(clients.map(c=>c.close()))
  lines.close()
  server.kill("SIGTERM")
  await closed
  await rm(temp,{recursive:true,force:true})
}
