import assert from "node:assert/strict"
import {launch,button,label,show,screenshot} from "./harness.mjs"

await launch(async({open,request,command,data,test})=>{
  const page=await open(),second=await open()
  const click=name=>button(page,name).click()
  const text=value=>page.getByText(value,{exact:false}).first().waitFor()
  for(const p of [page,second]){
    await show(p,"MCP peer")
    await button(p,"Load MCP example").click()
    await label(p,"MCP policy JSON").waitFor()
  }
  const source=label(page,"MCP policy JSON")
  const sample=JSON.parse(await source.inputValue())
  assert(!sample.sampling&&!sample.elicitation)
  await source.fill(JSON.stringify({...sample,sampling:true}))
  assert(await button(page,"Apply MCP policy").isDisabled())
  await label(page,"Only isolated stub clients will connect").check()
  assert(await button(page,"Apply MCP policy").isEnabled())
  await source.fill(JSON.stringify({...sample,elicitation:true}))
  assert(await button(page,"Apply MCP policy").isDisabled())
  await source.fill(JSON.stringify({...sample,page_size:0}))
  await click("Apply MCP policy")
  await text("invalid mcp config")
  await source.fill(JSON.stringify(sample))
  await click("Apply MCP policy")
  await text("Policy installed")
  await text(data+"/mcp")
  await button(second,"Refresh peer").click()
  await second.getByText(/Another owner changed/).waitFor()
  assert(await button(second,"Apply MCP policy").isDisabled())
  const version="2026-07-28"
  const send=async(id,method,extra={})=>{
    const body={jsonrpc:"2.0",id,method,params:{...extra,_meta:{
      "io.modelcontextprotocol/protocolVersion":version,"io.modelcontextprotocol/clientCapabilities":{}}}}
    return request(body,test,{"x-mock-actor":"developer","x-mock-run":"demo","Mcp-Method":method,"MCP-Protocol-Version":version,
      Accept:"application/json, text/event-stream",...(extra.name?{"Mcp-Name":extra.name}:{})},"/mcp")
  }
  for(const op of ["server/discover","prompts/list","resources/list","tools/list"]){
    const res=await send(1,op)
    assert.equal(res.status,200)
  }
  const res=await send(2,"tools/call",{name:"secret_tool",arguments:{text:"SECRET_SENTINEL"}})
  assert.equal((await res.json()).error.code,-32602)
  await click("Refresh peer")
  await text("server/discover")
  const visible=await page.locator("body").innerText()
  assert(!visible.includes("SECRET_SENTINEL")&&!visible.includes("secret_tool")&&!visible.includes(test))
  await screenshot(page,"mcp")
  await click("Cut next reply")
  await text("Next HTTP tool response")
  assert((await (await send(3,"tools/call",{name:"none"})).text()).endsWith('{"jsonrpc":'))
  await click("Disable 2026-07-28")
  await text("Provider endpoints remain available")
  assert.equal((await send(4,"server/discover")).status,400)
  assert.deepEqual((await command("mcp")).config.versions,["2025-11-25"])
  await click("Disable 2025-11-25")
  await text("No protocol revision is active")
  assert.equal((await request({model:"demo-a",messages:[{role:"user",content:"Hello"}]})).status,200)
  await second.close()
  console.log("M31: Studio revision controls, optional input guard, concurrent policy review, redacted methods, partial delivery and regular chat passed")
})
