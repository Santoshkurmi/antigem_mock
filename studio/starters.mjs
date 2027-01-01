/** M64. Walk through the same steps as the README with a private root. */
import assert from "node:assert/strict"
import {mkdtemp,readFile,rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {button,label,launch,screenshot} from "./harness.mjs"

const folder=await mkdtemp(join(tmpdir(),"studio-guide-"))
try{
  await launch(async({open,command})=>{
    const p=await open()
    const press=name=>button(p,name).and(p.locator(":enabled")).press("Enter")
    const field=name=>label(p,name)
    const text=msg=>p.getByText(msg,{exact:false}).first().waitFor()
    const path=join(folder,"stock/project.json")
    try{
      await field("Endpoint path").waitFor()
      assert.equal(await p.locator(".brand small").innerText(),"API MOCK")
      await press("Guided projects")
      await press("Check example")
      await text("Example matched · HTTP 200")
      await field("New or saved folder").fill("stock")
      await p.evaluate(()=>window.scrollTo(0,0))
      await screenshot(p,"starter-projects")
      await press("Leave guide")
      assert.equal(await field("Endpoint path").inputValue(),"/quote")
      assert.equal((await command("services")).active,null)
      await press("Starters")
      await button(p,"Form inventory").and(p.locator('[aria-pressed="true"]')).waitFor()
      assert.equal(await field("New or saved folder").inputValue(),"stock")
      await press("Check example")
      await press("Create starter folder")
      await text("Starter ready.")
      const original=await readFile(path)
      await press("Starters")
      for(const name of ["Simulated ledger","Chat replies","Authenticated shop","Media processing","SaaS permissions","Device telemetry"]){
        await press(name)
        await press("Check example")
        await text("Example matched")
      }
      await field("New or saved folder").fill("stock")
      await press("Create starter folder")
      await p.locator(".svc [role=alert]").waitFor()
      assert.deepEqual(await readFile(path),original)
      await press("Leave guide")
      await press("Undo")
      assert.equal(await field("Endpoint path").inputValue(),"/quote")
      await press("Starters")
      await press("Form inventory")
      await field("New or saved folder").fill("stock")
      for(const width of [390,320]){
        await p.setViewportSize({width,height:812})
        assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
      }
      await press("Resume saved folder")
      await text("Starter ready.")
      await press("Review changes")
      await text("Review complete.")
      await press("Activate")
      await text("Service active at revision 1")
      await press("Starters")
      await press("Run starter collection")
      await text("Collection passed")
      await press("Open reference")
      await press("Generate reference")
      await text("Ready to review")
      await press("Use reference")
      await field("Search operations").waitFor()
      assert.deepEqual(await readFile(path),original)
      console.log("M64: keyboard walkthrough previewed seven starters, cancelled, preserved a folder, resumed, activated, ran the collection and generated docs at 320 pixels")
    }catch(e){
      console.log((await p.locator("main").innerText()).slice(0,1050))
      throw e
    }
  },["--services","--service-root",folder])
}finally{await rm(folder,{recursive:true,force:true})}

await launch(async({open})=>{
  const p=await open()
  const click=name=>button(p,name).click()
  await label(p,"Endpoint path").waitFor()
  await click("Starters")
  await click("Chat replies")
  await click("Check example")
  await click("Use as draft")
  await p.getByText("Starter ready.",{exact:false}).waitFor()
  assert.equal(await label(p,"Endpoint path").inputValue(),"/messages")
  await click("Undo")
  assert.equal(await label(p,"Endpoint path").inputValue(),"/quote")
  console.log("M64: no folder required for a draft. Undo restored the pricing example")
},["--services"])
