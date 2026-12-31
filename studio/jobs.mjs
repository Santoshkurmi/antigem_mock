import assert from "node:assert/strict"
import {createServer} from "node:http"
import {tmpdir} from "node:os"
import {mkdtemp,writeFile,rm} from "node:fs/promises"
import {join} from "node:path"
import {once} from "node:events"
import {launch,button,label,screenshot} from "./harness.mjs"

const folder=await mkdtemp(join(tmpdir(),"job-target-"))
const file=join(folder,"targets.json")
const received=[]
const peer=createServer(async(req,res)=>{
  const bytes=[]
  for await(const part of req)bytes.push(part)
  const body=JSON.parse(Buffer.concat(bytes))
  received.push(body)
  res.setHeader("content-type","application/json")
  res.end(JSON.stringify({ack:body.id}))
})
peer.listen(0,"127.0.0.1")
await once(peer,"listening")
await writeFile(file,JSON.stringify({schema:"antigem.targets/v1",targets:[{
  id:"sink",kind:"fixture",host:"127.0.0.1",address:"127.0.0.1",port:peer.address().port,transport:"http",
  methods:["POST"],paths:["/receive"],effect:"write",data:"synthetic",ttl_seconds:90,calls:4,per_second:4,operators:["owner"]
}]}),{mode:0o600})
try{
  await launch(async({open,command,request})=>{
    const page=await open()
    const click=name=>button(page,name).click()
    const text=t=>page.getByText(t,{exact:false}).first().waitFor()
    const field=name=>label(page,name)
    const status=()=>command("service-jobs",{action:"job_status",scope:{service:"shop",tenant:"default",run:"main"}})
    try{
      await field("Template").selectOption("jobs")
      await click("Use template")
      await text("Scheduled shop ·")
      await click("Review changes")
      await text("Review complete")
      await click("Activate")
      await text("Service active at revision 1")
      await click("Scheduler")
      await click("Pause clock")
      await button(page,"Resume clock").waitFor()
      await field("Fail first").fill("1")
      await field("Attempts").fill("1")
      await click("Schedule job")
      await text("Applied enqueue")
      await click("Advance time")
      await text("started")
      await click("Advance time")
      await text("attempts exhausted")
      await screenshot(page,"jobs-retry")
      await click("Retry job")
      await text("Applied retry")
      await click("Advance time")
      await text("synthetic effect")
      await click("Compensate")
      await click("Confirm job action")
      await text("synthetic effect reversed")
      assert.equal((await status()).jobs[0].effects,0)
      await click("Replay locally")
      await text("Local replay sends nothing")
      await click("Subscribe")
      await text("Applied subscribe")
      await click("Resume clock")
      await button(page,"Pause clock").waitFor()
      const order=await request({items:[{id:"p1",quantity:1}],coupon:"SAVE20"},undefined,
        {"Idempotency-Key":"browser-order"},"/services/v1/shop/api/orders")
      assert.equal(order.status,201)
      await click("Load jobs")
      const delivery=page.locator(".svc-item").filter({hasText:"delivery-"}).first()
      await delivery.click()
      const ticket=await command("service-client",{action:"client_target_request",profile:"sink"})
      await command("service-client",{action:"client_target_decide",id:ticket.id,allow:true})
      // Freeze after the invoice has settled so it cannot invalidate the delivery review.
      await page.waitForFunction(()=>[...document.querySelectorAll(".svc-item")].some(n=>n.textContent.includes("invoice")&&n.textContent.includes("complete")))
      await click("Pause clock")
      await button(page,"Resume clock").waitFor()
      await click("Review delivery")
      await button(page,"Send callback").waitFor()
      assert.equal(received.length,0)
      await screenshot(page,"jobs-preview")
      await click("Send callback")
      await text("acknowledged")
      assert.equal(received.length,1)
      assert.equal(received[0].data.total_cents,400)
      await click("Replay locally")
      await text("Local replay sends nothing")
      assert.equal(received.length,1)
      await click("Drain queue")
      await click("Confirm job action")
      await button(page,"Resume queue").waitFor()
      assert((await status()).drained)
      for(const width of [820,390,320]){
        await page.setViewportSize({width,height:850})
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
      }
      console.log("M55A: Studio clock, scheduled failure, retry, compensation, local replay, callback review, delivery and drain passed")
    }catch(error){
      await screenshot(page,"job-failure")
      console.log((await page.locator("main").innerText()).slice(0,1400))
      throw error
    }
  },["--services","--client-targets",file])
}finally{peer.closeAllConnections();peer.close();await rm(folder,{recursive:true,force:true})}
