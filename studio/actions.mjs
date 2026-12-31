import assert from "node:assert/strict"
import {createServer} from "node:http"
import {mkdtemp,readFile,writeFile,rm} from "node:fs/promises"
import {join} from "node:path"
import {tmpdir} from "node:os"
import {once} from "node:events"
import {launch,button,label,screenshot} from "./harness.mjs"

const folder=await mkdtemp(join(tmpdir(),"service-action-"))
const path=join(folder,"actions.json")
const peer=createServer(async(req,res)=>{
  const chunks=[]
  for await(const chunk of req)chunks.push(chunk)
  calls.push(JSON.parse(Buffer.concat(chunks)))
  res.setHeader("content-type","application/json")
  res.end(JSON.stringify({width:360,height:270,omitted:"peer-only"}))
})
const calls=[]
peer.listen(0,"127.0.0.1")
await once(peer,"listening")
const data=JSON.parse(await readFile("examples/service-actions.json","utf8"))
const profile={...data.actions[0],id:"size",adapter:{kind:"http",port:peer.address().port,path:"/size"},retain:true}
await writeFile(path,JSON.stringify({...data,actions:[profile]}),{mode:0o600})
try{
  await launch(async({open,command})=>{
    const page=await open()
    const click=name=>button(page,name).click()
    const field=t=>label(page,t)
    const text=t=>page.getByText(t,{exact:false}).first().waitFor()
    const state=()=>command("service-actions",{action:"action_status"})
    try{
      await field("Template").selectOption("inventory")
      await click("Use template")
      await text("Inventory ·")
      await click("Review changes")
      await text("Review complete")
      await click("Activate")
      await text("Service active at revision 1")
      await click("Actions")
      await click("Register action")
      await text("Temporary action registered")
      await click("Run action")
      await text('"width": 240')
      await click("Prepare replay")
      await click("Run action")
      await text("Result · copy")
      await page.getByText("complete",{exact:true}).first().waitFor()
      assert.equal(calls.length,0)
      await field("Action profile").selectOption("size")
      await field("Invocation ID").fill("query1")
      await field("Action mode").selectOption("record")
      await click("Use approved call")
      await page.getByRole("alert").first().waitFor()
      assert.equal(calls.length,0)
      await click("Request approval")
      await click("Approve once")
      await text("One use approved")
      await click("Use approved call")
      await text('"width": 360')
      assert.equal(calls.length,1)
      assert(!(await page.locator("main").innerText()).includes("peer-only"))
      await page.getByText("External actions",{exact:true}).scrollIntoViewIfNeeded()
      await screenshot(page,"action-receipt")
      await click("Prepare replay")
      await click("Run action")
      await text("Result · copy")
      await text('"width": 360')
      assert.equal(calls.length,1)
      const manual={...profile,id:"manual",adapter:{kind:"manual"},timeout_ms:5000}
      await field("Action definition").fill(JSON.stringify(manual))
      await click("Register action")
      await field("Invocation ID").fill("approve1")
      await click("Run action")
      await click("Submit response")
      await text('"width": 240')
      await field("Invocation ID").fill("stop1")
      await click("Run action")
      await click("Cancel action")
      await text("cancelled")
      await click("Stop live calls")
      await click("Confirm stop")
      await text("Live access disabled")
      assert((await state()).disabled)
      for(const width of [820,390,320]){
        await page.setViewportSize({width,height:850})
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
      }
      console.log("M55C: browser image action, denial, one-use approval, local delivery, projection, replay, manual and stop passed")
    }catch(error){
      await screenshot(page,"action-failure")
      console.log((await page.locator("main").innerText()).slice(0,1850))
      throw error
    }
  },["--services","--service-actions",path])
}finally{
  peer.closeAllConnections()
  peer.close()
  await rm(folder,{recursive:true,force:true})
}
