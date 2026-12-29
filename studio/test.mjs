import {chromium} from "playwright-core"
import assert from "node:assert/strict"
import {spawn} from "node:child_process"
import {once} from "node:events"
import {readFile} from "node:fs/promises"
import {createInterface} from "node:readline"

const server=spawn("target/release/antigem-mock",["serve","--scenario","examples/preview.yaml"],{stdio:["ignore","pipe","inherit"]})
const lines=createInterface(server.stdout)
let browser
try {
  const [line]=await Promise.race([once(lines,"line"),once(server,"exit").then(()=>{throw Error("server stopped early")})])
  const {data,control,credentials}=JSON.parse(line)
  const {test}=JSON.parse(await readFile(credentials,"utf8"))
  const unexpected=[]
  browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,
    args:["--disable-background-networking","--disable-sync","--disable-component-update","--disable-default-apps","--disable-domain-reliability","--no-first-run"]})
  const page=await browser.newPage({viewport:{width:1280,height:820},colorScheme:"light"})
  page.setDefaultTimeout(6000)
  page.on("pageerror",e=>unexpected.push(e.name))
  page.on("request",r=>{if(!r.url().startsWith(control+"/"))unexpected.push("foreign origin")})
  const screenshot=async name=>{
    if(process.env.SHOTS)await page.screenshot({path:process.env.SHOTS+"/"+name+".png"})
  }
  await page.goto(control)
  const button=name=>page.getByRole("button",{name,exact:true})
  await button("Connect").waitFor()
  await screenshot("locked")
  await page.getByLabel("Owner key").fill(test)
  await button("Connect").click()
  await page.getByRole("alert").waitFor()
  await page.locator('input[type=file]').setInputFiles(credentials)
  await button("Pause").waitFor()
  await button("Pause").click()
  const send=async(text,stream,model="demo-a")=>{
    const r=await fetch(data+"/openai/v1/chat/completions",{method:"POST",headers:{"Content-Type":"application/json",Authorization:"Bearer "+test},
      body:JSON.stringify({model,stream,messages:[{role:"user",content:text}]})})
    try{await r.text()}catch{if(text!=="Interrupt")throw new Error("unexpected transfer failure")}
    return r.status
  }
  assert.equal(await send("Hello",false),200)
  assert.equal(await send("Hello",true),200)
  assert.equal(await send("Throttle",false),429)
  assert.equal(await send("missing",false,"none"),404)
  assert.equal(await send("Interrupt",true),200)
  assert.equal(await send("<script>PRIVATE_MARKER</script>",false),200)
  assert.equal(await send("Hello",true),200)
  const items=page.locator("button.item")
  assert.equal(await items.count(),0)
  await button("Resume").click()
  await page.getByText("Request #7",{exact:true}).waitFor()
  assert.equal(await items.count(),7)
  assert(!(await page.locator("body").innerText()).includes("PRIVATE_MARKER"))
  await screenshot("traffic")
  await button("Errors").click()
  assert.equal(await items.count(),3)
  await button("Streams").click()
  assert.equal(await items.count(),3)
  await items.nth(1).focus()
  await page.keyboard.press("Enter")
  await page.getByText("Request #5",{exact:true}).waitFor()
  await page.setViewportSize({width:375,height:780})
  await page.emulateMedia({colorScheme:"dark",reducedMotion:"reduce"})
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth))
  await screenshot("mobile")
  const sample={schema:"antigem.rules/v1",id:"large",revision:2,on_miss:"fail",
    generators:{tiny:{kind:"utf8_text",repeat:{index:"n",times:24,body:[{text:"x"}]}}},
    rules:[{id:"chunk",priority:1,when:{field:"model",eq:"demo-a"},actions:[{generate:"tiny"},{finish:"stop"}]}]}
  const {owner}=JSON.parse(await readFile(credentials,"utf8"))
  assert.equal((await fetch(control+"/control/v1/scenario",{method:"POST",
    headers:{Authorization:"Bearer "+owner,"content-type":"application/json"},
    body:JSON.stringify({expected:1,scenario:sample})})).status,200)
  assert.equal(await send("probe",true),200)
  await button("All").click()
  await page.getByText("Final SHA-256",{exact:true}).waitFor()
  assert.equal(await page.getByText("24",{exact:true}).count(),1)
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth))
  await button("Lock").click()
  await button("Connect").waitFor()
  assert.equal(await items.count(),0)
  assert.equal(await page.evaluate(()=>localStorage.length+sessionStorage.length),0)
  assert.deepEqual(unexpected,[])
  console.log("Studio:",await browser.version(),"lock, inspection, filters, keyboard, mobile and same-origin checks passed")
}finally{
  await browser?.close()
  if(server.exitCode===null){server.kill("SIGTERM");await once(server,"exit")}
  lines.close()
}
