import {launch,button,label,screenshot} from "./harness.mjs"
import assert from "node:assert/strict"

await launch(async({open,command})=>{
  const page=await open()
  const click=name=>button(page,name).click()
  const field=name=>label(page,name)
  const text=t=>page.getByText(t,{exact:false}).first().waitFor()
  try{
    await field("Template").selectOption("peers")
    await click("Use template")
    await text("Local devices ·")
    await field("Connection limit").fill("3")
    await field("Connection limit").blur()
    await click("Review changes")
    await text("Review complete")
    await click("Activate")
    await text("Service active at revision 1")
    await click("Open device client")
    await text("Device client")
    await click("Start listener")
    await text("of 3 peers connected")
    await click("Play and check")
    await text("Packet checks passed")
    await text('"reading": 42')
    if(process.env.SHOTS){
      await page.evaluate(()=>window.scrollTo(0,0))
      await screenshot(page,"network-devices")
    }
    await field("Packets").fill('[{"at_ms":0,"hex":"001843","expect_fields":{"reading":42}}]')
    await click("Play and check")
    await text("Packet checks failed")
    await click("Stop listener")
    await button(page,"Start listener").waitFor()
    await field("Device service").selectOption("beacon")
    await click("Start listener")
    await click("Generate pair")
    await click("Play and check")
    await text("Packet checks passed")
    await text("00010203")
    for(const width of [820,390,320]){
      await page.setViewportSize({width,height:840})
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
    }
    await click("Stop listener")
    await button(page,"Start listener").waitFor()
    assert.deepEqual((await command("service-peers",{action:"peer_status"})).listeners,[])
    console.log("M57A: device editor, TCP field match and mismatch, generated UDP pair, narrow layout and stop passed")
  }catch(e){
    console.log((await page.locator("main").innerText()).slice(0,1550))
    await screenshot(page,"devices-failed")
    throw e
  }
},["--services"])
