import {launch,button,label} from "./harness.mjs"
import {readFile} from "node:fs/promises"
import assert from "node:assert/strict"

await launch(async({open,command})=>{
  const p=await open()
  const click=v=>button(p,v).click()
  const field=v=>label(p,v)
  const text=v=>p.getByText(v,{exact:false}).first().waitFor()
  const status=()=>command("services",{action:"handoff_status"})
  const download=async name=>{
    const pending=p.waitForEvent("download")
    await click(name)
    return readFile(await (await pending).path(),"utf8")
  }
  try{
    await field("Template").selectOption("shop")
    await click("Use template")
    await text("Persistent shop ·")
    await click("Review changes")
    await text("Review complete")
    await click("Activate")
    await text("Service active at revision 1")
    await click("Reference")
    await click("Generate reference")
    await click("Use reference")
    await click("Prepare handoff")
    await click("Cancel handoff")
    await button(p,"Use handoff").waitFor({state:"hidden"})
    assert.equal((await status()).current,null)
    await field("Annotate operation").selectOption("shop.data.orders.create")
    await field("Implementation note").fill("Check the stock decrement.")
    await click("Prepare handoff")
    await text("Handoff ready · 15 operations · 1 note")
    await click("Use handoff")
    await text("Selected handoff")
    assert((await download("Implementation guide")).includes("Check the stock decrement."))
    assert((await download("TypeScript types")).includes("shop.data.orders.create"))
    assert.equal(JSON.parse(await download("Portable requests")).requests.length,15)
    assert((await download("Contract checks")).includes("verifyOperation"))
    const first=(await status()).current
    await field("Implementation note").fill("Check the transaction.")
    await click("Prepare handoff")
    await click("Use handoff")
    await button(p,"Restore earlier handoff").waitFor()
    assert.notEqual((await status()).current.id,first.id)
    await click("Restore earlier handoff")
    await text(first.id.slice(0,10))
    assert.equal((await status()).current.id,first.id)
    await p.setViewportSize({width:320,height:900})
    assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    console.log("M60: Studio generated and restored the handoff, verified notes, client artifacts and mobile view")
  }catch(e){
    console.log((await p.locator("main").innerText()).slice(-1080))
    throw e
  }
},["--services","--service-storage","memory"])
