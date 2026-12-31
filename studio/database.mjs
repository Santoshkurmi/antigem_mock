import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {mkdtemp,readFile,rm} from "node:fs/promises"
import {join} from "node:path"
import {tmpdir} from "node:os"
import {launch,button,label,screenshot} from "./harness.mjs"

const root=await mkdtemp(join(tmpdir(),"dbstudio-"))
const exe=process.env.EXE??"target/release/antigem-mock"
const args=["--services","--service-root",root,"--service-project","shop"]
try{
  execFileSync(exe,["services",root,"init-store","shop"])
  await launch(async({open,command,request,test})=>{
    const page=await open()
    const press=name=>button(page,name).press("Enter")
    const text=t=>page.getByText(t,{exact:false}).first().waitFor()
    const confirm=async()=>{
      await press("Confirm action")
      // A preview object also contains "applied": false. Wait for the
      // post-commit success notice after the review panel has closed.
      await button(page,"Confirm action").waitFor({state:"hidden"})
      await page.locator('.svc-notice[role="status"]').filter({hasText:/^Applied /}).waitFor()
    }
    const choose=name=>page.locator(".db .svc-item").filter({hasText:name}).press("Enter")
    try{
      await press("Database")
      await choose("products")
      await text("Blue mug")
      await screenshot(page,"db-rows")
      await button(page,"p1").click()
      await label(page,"price").fill("425")
      await label(page,"price").blur()
      await press("Preview row")
      await text("Review · PATCH")
      const read=async()=>await (await request(null,test,{},"/services/v1/shop/api/products/p1")).json()
      assert.equal((await read()).price,500)
      await confirm()
      assert.equal((await read()).price,425)
      await label(page,"Select p1").check()
      await press("Export selected (1)")
      const [file]=await Promise.all([page.waitForEvent("download"),press("Confirm action")])
      const exportData=JSON.parse(await readFile(await file.path(),"utf8"))
      assert.equal(exportData.seeds.default.products[0].id,"p1")
      assert(!("cost" in exportData.seeds.default.products[0]))
      await press("Recovery")
      await press("Snapshot");await confirm()
      await press("Compare snapshot");await text('"changed": 0')
      let delayed=0
      await page.route("**/control/v1/services",async route=>{
        const payload=route.request().postDataJSON()
        if(payload?.reviewed&&payload.request?.task?.op==="backup"){
          delayed++
          await new Promise(resolve=>setTimeout(resolve,180))
        }
        await route.continue()
      })
      await press("Back up run");await confirm()
      assert.equal(delayed,1)
      await page.unroute("**/control/v1/services")
      await press("Restore copy");await confirm()
      const info=await command("services",{action:"data_status",service:"shop",tenant:"default",run:"copy"})
      assert.equal(info.counts.products,3)
      await press("Jobs");await press("Queue job");await confirm()
      await text("pending")
      await press("Schema")
      await label(page,"New field").fill("stock_value")
      await label(page,"Value type").selectOption("integer")
      await label(page,"Compute").selectOption("multiply")
      await label(page,"Source fields").fill("price,stock")
      await label(page,"Index").check()
      await press("Add field to draft")
      await text("stock_value")
      await press("Review migration")
      await text("Review · Migrate database")
      await screenshot(page,"db-migration")
      await confirm()
      await press("Rows")
      await text("stock_value")
      assert.equal((await read()).stock_value,425)
      await press("Import")
      await label(page,"Input rows").fill('[{"id":"p7","sku":"F7","label":"Sample","stock":3,"price":50}]')
      await label(page,"Column mapping").fill('{"label":"name"}')
      await press("Review bulk changes")
      await confirm()
      await press("Rows")
      await text("Sample")
      await label(page,"Query parameters").fill("filter[stock_value][eq]=150&aggregate=sum:price")
      await press("Apply query")
      await text("1 matching rows")
      await text("Aggregate 50")
      for(const width of [320,390,850,1260]){
        await page.setViewportSize({width,height:840})
        assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),String(width))
      }
      console.log("M52B: visual row review, screened seed, snapshot, backup, job, computed index, migration and bulk mapping passed")
    }catch(e){
      await screenshot(page,"db-debug")
      console.log((await page.locator("main").innerText()).slice(0,1050))
      throw e
    }
  },args)
  await launch(async({open})=>{
    const page=await open()
    await button(page,"Database").press("Enter")
    await page.getByText("readonly",{exact:false}).first().waitFor()
    assert(await button(page,"+ Add row").isDisabled())
    await page.locator(".db .svc-item").filter({hasText:"products"}).click()
    await page.getByText("Sample").first().waitFor()
    console.log("M52B: migrated schema reopened in read-only Studio")
  },[...args,"--service-storage","readonly"])
}finally{await rm(root,{recursive:true,force:true})}
