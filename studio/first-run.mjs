import assert from "node:assert/strict"
import {mkdtemp,rm} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {launch,button,label,show,screenshot} from "./harness.mjs"

// Follow the published walkthrough from a fresh standalone session.
const folder=await mkdtemp(join(tmpdir(),"first-chat-"))
const catalog=join(folder,"catalog.json"),scenario=join(folder,"scenario.json")
try{
await launch(async({open,request,control,test})=>{
  const p=await open()
  const click=name=>button(p,name).click()
  const field=name=>label(p,name).first()
  const result=text=>p.locator(".trial-result").filter({hasText:text}).waitFor()
  const picture=async name=>{
    assert(!(await p.locator("body").innerText()).includes(test))
    assert(!/mock-(?:owner|test|studio|viewer)-/.test(await p.locator("body").innerText()))
    assert.equal(p.url(),control+"/")
    await screenshot(p,name)
  }
  await p.locator(".trial button[type=submit]:enabled").waitFor()
  assert.equal(await field("Model").inputValue(),"demo-a")
  assert.equal(await field("Message").inputValue(),"Hello")
  await click("Send request")
  await result("Hello, local client!")
  await p.locator("[data-row='1']").waitFor()
  await p.getByText("HTTP status",{exact:true}).waitFor()
  await picture("first-request")
  await p.setViewportSize({width:390,height:844})
  assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
  await field("Message").fill("Throttle")
  await click("Send request")
  await result("429")
  await click("Send request")
  await result("Retry accepted.")
  await p.setViewportSize({width:1320,height:880})
  await p.reload()
  await button(p,"Pause").waitFor()

  await show(p,"Models")
  await click("Add model")
  await field("Model ID").fill("shop-bot")
  await field("Context window").fill("32768")
  await field("Output limit").fill("2048")
  await picture("add-model")
  await click("Review changes")
  await click("Activate catalog")
  await p.getByText("Catalog activated · r2",{exact:true}).waitFor()

  await show(p,"Test keys")
  await field("Key label").fill("shop-web")
  await field("Provider scope").selectOption("openai")
  await field("Restrict model IDs").check()
  await field("shop-bot").check()
  await picture("issue-key")
  await click("Issue key")
  const key=await p.locator(".secret code").innerText()
  await click("Hide")
  const message=(model,text="Hello")=>({model,messages:[{role:"user",content:text}]})
  assert.equal((await request(message("shop-bot"),key)).status,200)
  assert.equal((await request(message("demo-a"),key)).status,404)
  await show(p,"Providers")
  await field("Model").selectOption("shop-bot")
  await picture("connect-app")

  await show(p,"Scenarios")
  await field("Example scenario").selectOption("hello")
  await click("Load example")
  await p.getByText("greet",{exact:true}).first().waitFor()
  await field("Value").fill("shop-bot")
  await field("Value").blur()
  const text="Your order is ready for pickup."
  await field("Reply text").fill(text)
  await field("Reply text").blur()
  if(process.env.SHOTS){
    await p.setViewportSize({width:1320,height:1840})
    await p.evaluate(()=>window.scrollTo(0,0))
    await picture("custom-reply")
    await p.setViewportSize({width:1320,height:880})
  }
  await click("Review draft")
  await click("Activate scenario")
  await p.getByText("Scenario activated · r2",{exact:true}).waitFor()
  await show(p,"Requests")
  await click("Try a request")
  await field("Model").selectOption("shop-bot")
  await field("Test key").selectOption("2")
  await click("Send request")
  await result(text)
  await p.locator("[data-row='6']").waitFor()
  await click("Decision")
  await p.locator("summary").filter({hasText:"greet"}).first().waitFor()
  await picture("shop-result")
  assert.equal((await (await request(message("shop-bot"),key)).json()).choices[0].message.content,text)
  assert.equal((await request(message("shop-bot","hello"),key)).status,409)
  const save=async(button,path)=>{
    const [item]=await Promise.all([p.waitForEvent("download"),click(button)])
    await item.saveAs(path)
  }
  await show(p,"Models")
  await save("Export draft",catalog)
  await show(p,"Scenarios")
  await click("JSON")
  await save("Export source",scenario)
  await click("Lock")
  await button(p,"Connect").waitFor()
  await p.reload()
  await button(p,"Connect").waitFor()
  console.log("Studio first run, model, restricted key, chat simulation, rate limit, retries and lock passed")
},[],true)

await launch(async({request})=>{
  const response=await request({model:"shop-bot",messages:[{role:"user",content:"Hello"}]})
  assert.equal((await response.json()).choices[0].message.content,"Your order is ready for pickup.")
  console.log("Restart with the exported model catalog and scenario passed")
},["--catalog",catalog,"--scenario",scenario],true)
}finally{
  await rm(folder,{recursive:true,force:true})
}

// The test launcher supplies a fresh network namespace for wildcard listeners.
if(process.env.TEST_LAN==="1")await launch(async({open,data})=>{
  const p=await open()
  await show(p,"Providers")
  await label(p,"App location").selectOption("phone")
  const ip=label(p,"Computer’s Wi-Fi IPv4 address")
  await ip.fill("127.0.0.1")
  await p.getByRole("alert").waitFor()
  await ip.fill("192.168.50.8")
  await p.getByText(data.replace("127.0.0.1","192.168.50.8")+"/openai/v1",{exact:true}).waitFor()
  await screenshot(p,"phone-provider")
  console.log("Studio generated phone base URL from local Wi-Fi address")
},["--host","0.0.0.0"],true)
