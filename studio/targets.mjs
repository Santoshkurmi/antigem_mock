import assert from "node:assert/strict"
import {createServer} from "node:http"
import {mkdtemp,writeFile,rm} from "node:fs/promises"
import {join} from "node:path"
import {tmpdir} from "node:os"
import {once} from "node:events"
import {launch,button,label,screenshot,show} from "./harness.mjs"

const seen=[]
const peer=createServer((req,res)=>{
  seen.push(req.url)
  res.setHeader("content-type","application/json")
  if(req.url==="/hold"){res.write("wait");return}
  res.end('{"color":"blue"}')
})
peer.listen(0,"127.0.0.1")
await once(peer,"listening")
const root=await mkdtemp(join(tmpdir(),"target-check-"))
const file=join(root,"profiles.json")
await writeFile(file,JSON.stringify({schema:"antigem.targets/v1",targets:[{
  id:"orders",kind:"fixture",host:"127.0.0.1",address:"127.0.0.1",port:peer.address().port,transport:"http",
  methods:["GET"],paths:["/colors","/hold"],effect:"read",data:"synthetic",ttl_seconds:120,calls:5,per_second:10,
  operators:["owner"],capture:true,bearer:"local-identity-only"
}]}),{mode:0o600})
try{
  await launch(async({open,command})=>{
    const page=await open()
    const click=name=>button(page,name).click()
    const text=s=>page.getByText(s,{exact:false}).first().waitFor()
    const status=()=>command("service-client",{action:"client_target_status"})
    await show(page,"API Client")
    await click("Targets")
    await click("Request access")
    assert(await button(page,"Preview target request").isDisabled())
    assert.deepEqual(seen,[])
    await click("Approve access #1")
    await click("Request capture")
    await click("Approve capture #2")
    await label(page,"Keep this response until capture expires").check()
    await click("Preview target request")
    const preview=page.locator('[aria-label="Effective request"]')
    await preview.waitFor()
    assert(!(await preview.innerText()).includes("local-identity-only"))
    assert.deepEqual(seen,[])
    await label(page,"Target path").selectOption("/hold")
    assert.equal(await button(page,"Send reviewed request").count(),0)
    await label(page,"Target path").selectOption("/colors")
    await click("Preview target request")
    await button(page,"Send reviewed request").waitFor()
    await screenshot(page,"target-grants")
    await click("Send reviewed request")
    await text('"blue"')
    await text("Grant #1 · Send 1")
    assert.deepEqual(seen,["/colors"])
    await click("View #1")
    await click("Revoke #2")
    await button(page,"Request capture").waitFor()
    assert(!await page.locator("body").innerText().then(v=>v.includes('"blue"')))
    await label(page,"Target path").selectOption("/hold")
    await click("Preview target request")
    await click("Send reviewed request")
    await text("4 bytes received")
    await click("Stop transfer")
    await text("cancelled")
    await click("Revoke #1")
    await button(page,"Request access").waitFor()
    await click("Request access")
    await click("Approve access #3")
    await button(page,"Revoke #3").waitFor()
    await click("Revoke all grants")
    await button(page,"Request access").waitFor()
    assert.equal((await status()).running.length,0)
    assert((await status()).tickets.every(v=>v.state==="revoked"))
    assert.deepEqual(seen,["/colors","/hold"])
    assert(!JSON.stringify(await status()).includes("local-identity-only"))
    for(const width of [890,390,320]){
      await page.setViewportSize({width,height:820})
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
    }
    console.log("M54C: Studio approval, separate capture, changed path, masked preview, receipt, stop and revoke passed")
  },["--services","--client-targets",file])
}finally{peer.closeAllConnections();peer.close();await rm(root,{recursive:true,force:true})}
