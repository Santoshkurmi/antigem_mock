import assert from "node:assert/strict"
import {launch,button,show,screenshot} from "./harness.mjs"

await launch(async({open,command})=>{
  const page=await open(),second=await open()
  const click=name=>button(page,name).click()
  const text=value=>page.getByText(value,{exact:false}).first().waitFor()
  for(const p of [page,second]){
    await show(p,"Agents")
    await button(p,"Start repair").waitFor()
  }
  await button(page,"Start coder first").press("Enter")
  await click("Run to write")
  await text("Write delivery unknown")
  await text("1 stale proposal")
  await text("failed → passed")
  await text("coder g1 → researcher g1")
  const task=page.locator(".team-tree button")
  assert.equal(await task.count(),5)
  await task.nth(2).press("Enter")
  await text("reread required")
  await task.nth(4).press("Enter")
  await text("simulated pass")
  await button(second,"Refresh team").click()
  await button(second,"Verify virtual file").waitFor()
  assert.equal((await command("team")).state.team.writes,1)
  await screenshot(page,"repair")
  for(const width of [320,375,768,981,1320]){
    await page.setViewportSize({width,height:880})
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  }
  await click("Verify virtual file")
  await text("Verified one virtual write")
  await click("Start repair")
  await page.getByRole("button",{name:/Step · coordinator · dispatch/}).click()
  await text("1/3 active children")
  await click("Cancel team")
  await text("2 canceled")
  const v=await command("team")
  assert.equal(v.state.reserved,0)
  assert.equal(v.state.team.writes,0)
  console.log("Repair tree, keyboard, actor histories, shared conflict, readback and cancellation passed")
})
