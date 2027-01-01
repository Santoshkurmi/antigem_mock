import assert from "node:assert/strict"
import {readFile} from "node:fs/promises"
import {launch,button,label} from "./harness.mjs"

await launch(async({open,command})=>{
  const p=await open()
  const click=name=>button(p,name).click()
  const field=name=>label(p,name)
  const text=v=>p.getByText(v,{exact:false}).first().waitFor()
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
    await text("Ready to review")
    await click("Discard generation")
    await button(p,"Use reference").waitFor({state:"hidden"})
    await click("Generate reference")
    await click("Use reference")
    await field("Search operations").fill("orders.create")
    await text("POST /services/v1/shop/api/orders")
    await field("Example body").fill(JSON.stringify({items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}))
    await button(p,"Try request").focus()
    await p.keyboard.press("Enter")
    await text("Rolled back")
    await text('"total_cents": 1120')
    const db=await command("services",{action:"data_status",service:"shop",tenant:"default",run:"main"})
    assert.equal(db.counts.orders,0)
    const download=async name=>{
      const pending=p.waitForEvent("download")
      await click(name)
      return readFile(await (await pending).path(),"utf8")
    }
    const offline=await download("Offline HTML")
    assert((await download("Printable PDF")).startsWith("%PDF-1.4"))
    assert.equal(JSON.parse(await download("OpenAPI")).openapi,"3.1.0")
    const view=await p.context().browser().newPage()
    view.setDefaultTimeout(5000)
    const outside=[]
    await view.route("**/*",r=>{outside.push(r.request().resourceType());return r.abort()})
    await view.setContent(offline)
    assert.equal(await view.getByRole("heading",{level:1}).count(),1)
    await view.getByRole("searchbox",{name:"Search reference"}).fill("orders.create")
    assert.equal(await view.locator("section:visible").count(),1)
    await button(view,"Clear").focus()
    await view.keyboard.press("Enter")
    assert.equal(await view.locator("section:visible").count(),17)
    await view.getByRole("link",{name:"GET /services/v1/shop/api/orders",exact:true}).click()
    assert(view.url().endsWith("#op-shop.data.orders.list"))
    for(const page of [view,p]){
      await page.setViewportSize({width:320,height:900})
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
    }
    assert.deepEqual(outside,[])
    await view.close()
    const project=JSON.parse(await readFile("examples/service-data.json","utf8"))
    project.services[0].database.collections.products.schema.properties.price.maximum=8000
    const args={expected:1,project}
    const review=await command("services",{action:"preview",...args})
    await command("services",{action:"activate",...args,reviewed:review.review})
    await click("Check revision")
    await text("Stale reference")
    await field("Search operations").fill("orders.create")
    assert(await button(p,"Try request").isDisabled())
    console.log("M59: Studio review, discard, keyboard checkout, searchable offline page, local links, exports, stale state and 320-pixel view passed")
  }catch(e){
    console.log((await p.locator("main").innerText()).slice(-950))
    throw e
  }
},["--services","--service-storage","memory"])
