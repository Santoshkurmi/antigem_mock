import {chromium} from "playwright-core"
import assert from "node:assert/strict"
import {spawn} from "node:child_process"
import {once} from "node:events"
import {readFile} from "node:fs/promises"
import {createInterface} from "node:readline"

export const button=(page,name)=>page.getByRole("button",{name,exact:true})
export const label=(page,name)=>page.getByLabel(name,{exact:true}).or(page.getByRole("combobox",{name,exact:true}))
export const show=async(page,name)=>{
  await page.getByRole("navigation").getByRole("button",{name:new RegExp("^"+name)}).click()
  await page.getByRole("heading",{name,level:1,exact:true}).waitFor()
}
export const screenshot=async(page,name)=>{
  if(process.env.SHOTS)await page.screenshot({path:process.env.SHOTS+"/"+name+".png"})
}
export async function launch(work,args=["--scenario","examples/preview.yaml"],automatic=false){
  const server=spawn(process.env.EXE??"target/release/antigem-mock",automatic?["ui",...args]:["serve","--require-key",...args],{stdio:["ignore","pipe","inherit"]})
  const lines=createInterface(server.stdout)
  const stopped=once(server,"exit")
  let browser
  try{
    const [line]=await Promise.race([once(lines,"line"),stopped.then(()=>{throw Error("startup failed")})])
    const {data,control,credentials}=JSON.parse(line)
    const {test,owner}=JSON.parse(await readFile(credentials,"utf8"))
    const errors=[],downloads=[]
    browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,args:[
      "--disable-background-networking","--disable-sync","--disable-component-update","--disable-default-apps",
      "--disable-domain-reliability","--no-first-run"]})
    const open=async()=>{
      const page=await browser.newPage({viewport:{width:1320,height:880},colorScheme:"light"})
      page.setDefaultTimeout(6500)
      page.on("download",item=>{
        downloads.push(item.path().then(path=>readFile(path,"utf8")).then(text=>{
          if(text.includes(owner)||text.includes(test)||/private_marker|secret_sentinel|mock-(?:owner|test|viewer)-/i.test(text)){
            errors.push("private export")
          }
        }).catch(()=>errors.push("download unreadable")))
      })
      page.on("pageerror",e=>errors.push(e.name))
      page.on("request",r=>{if(!r.url().startsWith(control+"/")||r.url().includes("mock-"))errors.push("unsafe URL")})
      await page.goto(control)
      if(!automatic)await page.locator("input[type=file]").setInputFiles(credentials)
      if(args.includes("--services"))await page.getByRole("heading",{name:"API Studio",level:1}).waitFor()
      else await button(page,"Pause").waitFor()
      return page
    }
    const command=async(path,body,expected=200)=>{
      const r=await fetch(control+"/control/v1/"+path,{method:body?"POST":"GET",headers:{
        Authorization:"Bearer "+owner,"content-type":"application/json"},body:body?JSON.stringify(body):undefined})
      assert.equal(r.status,expected,path)
      return r.json()
    }
    const request=(body,key=test,extra={},path="/openai/v1/chat/completions")=>fetch(data+path,{
        method:body?"POST":"GET",headers:{Authorization:"Bearer "+key,"content-type":"application/json",...extra},
        body:body?JSON.stringify(body):undefined})
    await work({open,command,request,data,control,test})
    await Promise.all(downloads)
    assert.deepEqual(errors,[])
  }finally{
    await browser?.close()
    if(server.exitCode===null){server.kill("SIGTERM");await stopped}
    lines.close()
  }
}
