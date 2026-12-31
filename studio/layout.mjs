import {chromium} from "playwright-core"
import {spawn} from "node:child_process"
import {once} from "node:events"
import {createInterface} from "node:readline"
import assert from "node:assert/strict"
const server=spawn(process.env.EXE??"target/release/antigem-mock",["serve","--require-key","--scenario","examples/preview.yaml"],{stdio:["ignore","pipe","inherit"]})
const ready=createInterface(server.stdout)
const {control,credentials}=JSON.parse((await once(ready,"line"))[0])
let browser
try{
  browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true})
  const page=await browser.newPage()
  page.setDefaultTimeout(5000)
  const alerts=[]
  page.on("pageerror",e=>alerts.push(e.name))
  const widths=[320,360,375,430,640,768,810,960,981,1024,1152,1366,1680]
  const test=async label=>{
    for(const width of widths){
      await page.setViewportSize({width,height:800})
      const result=await page.evaluate(()=>[document.documentElement.scrollWidth,window.innerWidth])
      if(result[0]>result[1])alerts.push([label,width,...result])
    }
  }
  await page.goto(control)
  await page.getByRole("button",{name:"Connect",exact:true}).waitFor()
  await test("lock")
  await page.locator("input[type=file]").setInputFiles(credentials)
  await page.getByRole("button",{name:"Pause",exact:true}).waitFor()
  const sections=["Overview","Requests","Manual queue","Sessions","Stream timeline","Runs","Test runner","API Studio","API Client","Providers","Models","Test keys","Scenarios","Workflows","Tool registry","MCP peer","Custom APIs","Agents","Virtual files","Replay packs","Projects","Settings"]
  for(const label of sections){
    await page.getByRole("navigation").getByRole("button",{name:new RegExp("^"+label)}).click()
    await page.getByRole("heading",{name:label,exact:true,level:1}).waitFor()
    await test(label)
  }
  assert.deepEqual(alerts,[])
  console.log("Layout bounds passed at",widths.length,"widths and",sections.length+1,"screens")
}finally{await browser?.close();server.kill("SIGTERM");ready.close()}
