import assert from "node:assert/strict"
import {launch,button,label,show} from "./harness.mjs"

await launch(async({open,command})=>{
  const p=await open()
  const click=name=>button(p,name).click()
  const field=name=>label(p,name)
  const text=v=>p.getByText(v,{exact:false}).first().waitFor()
  const narrow=async()=>{
    await p.setViewportSize({width:320,height:910})
    assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  }
  try{
    await field("Template").selectOption("mixed")
    await click("Use template")
    await text("Connected shop ·")
    await click("Review changes")
    await text("Review complete")
    await click("Activate")
    await text("Service active at revision 1")
    await click("Journeys")
    await click("Create journey")
    await text("Journey ready")
    await click("Run journey")
    await text("Acknowledged")
    await text("Total 1120 cents")
    await text("Order o1 is confirmed")
    const saved=await command("service-journeys",{action:"journey_status",run:"buyer1"})
    assert(saved.passed && saved.event_id)
    await narrow()
    await p.setViewportSize({width:1200,height:900})
    await show(p,"API Client")
    await click("GraphQL")
    await click("Purchase receipt")
    await click("Run operation")
    await text('"totalCents": 1120')
    await text('"id": "o1"')
    assert.equal(await button(p,"Purchase example").count(),0)
    await narrow()
    await field("Receipt actor").fill("bea")
    await click("Run operation")
    await p.getByRole("alert").first().waitFor()
    assert(!(await p.locator("main").innerText()).includes('"totalCents": 1120'))
    assert.equal((await command("service-journeys",{action:"journey_status",run:"buyer1"})).event_id,saved.event_id)
    console.log("M58: mixed Studio checkout, acknowledged event, local chat, scoped receipt and mobile view passed")
  }catch(e){
    console.log((await p.locator("main").innerText()).slice(0,1150))
    throw e
  }
},["--services"])
