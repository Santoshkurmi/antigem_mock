import {launch,button,label} from "./harness.mjs"
import {readFile} from "node:fs/promises"
import assert from "node:assert/strict"

await launch(async({open,command})=>{
  const p=await open()
  const click=name=>button(p,name).click()
  const text=s=>p.getByText(s,{exact:false}).first().waitFor()
  const field=name=>label(p,name)
  await field("Template").selectOption("grpc")
  await click("Use template")
  await text("gRPC station ·")
  const project=JSON.parse(await readFile("examples/service-grpc.json"))
  const buffer=Buffer.from(project.services[0].config.descriptor)
  await field("Local descriptor set").setInputFiles({name:"station.pb",mimeType:"application/octet-stream",buffer})
  await field("Watch interval in ms").fill("25")
  await field("Watch interval in ms").blur()
  await click("Review changes")
  await text("Review complete")
  await click("Activate")
  await text("Service active at revision 1")
  await click("Open gRPC client")
  await text("demo.v1.Sample")
  await text("oneof detail")
  await text("IDLE / ACTIVE")
  await click("Start gRPC listener")
  await text("0 active")
  for(const name of ["Echo","Collect","Chat","Watch"]){
    await field("RPC method").selectOption(name)
    await click("Run RPC")
    await text("Typed replies matched")
    const count=["Chat","Collect"].includes(name)?2:1
    await text("grpc-status 0 · x-received "+count)
  }
  await field("Expected replies").fill("[{}]")
  await click("Run RPC")
  await text("RPC check failed")
  await click("Restore sample")
  await field("End with UNAVAILABLE and expect status 14").check()
  await click("Run RPC")
  await text("grpc-status 14")
  await text("Typed replies matched")
  for(const width of [880,390,320]){
    await p.setViewportSize({width,height:910})
    assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
  }
  await click("Stop gRPC listener")
  await button(p,"Start gRPC listener").waitFor()
  const [station]=(await command("service-grpc",{action:"grpc_status"})).profiles
  assert.equal(station.listener,null)
  assert.equal(station.contract.interval_ms,25)
  console.log("M57D: descriptor import, fields, typed calls, mismatch, failure trailers, narrow layouts and stop passed")
},["--services"])
