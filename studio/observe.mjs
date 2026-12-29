import {chromium} from "playwright-core"
import assert from "node:assert/strict"
import {spawn} from "node:child_process"
import {once} from "node:events"
import {createInterface} from "node:readline"
import {join} from "node:path"
import {existsSync} from "node:fs"

const exe=process.env.EXE??"target/release/antigem-mock"
const browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,
  args:["--disable-background-networking","--disable-sync","--disable-component-update","--disable-default-apps","--disable-domain-reliability","--no-first-run"]})
const errors=[]
async function view(control,file){
  const page=await browser.newPage({viewport:{width:1360,height:860}})
  page.setDefaultTimeout(10000)
  page.on("pageerror",e=>errors.push(e.name))
  page.on("request",r=>{if(!r.url().startsWith(control+"/"))errors.push("off-origin")})
  await page.goto(control)
  await page.locator("input[type=file]").setInputFiles(file)
  await page.getByRole("button",{name:"Pause",exact:true}).waitFor()
  return page
}
async function large(){
  const test=spawn("python3",["-Bu","checks/observed.py",exe],{stdio:["pipe","pipe","inherit"]})
  const exit=once(test,"exit")
  const lines=createInterface(test.stdout)[Symbol.asyncIterator]()
  const {control,credentials}=JSON.parse((await lines.next()).value)
  const line=async value=>{
    for(;;){
      const n=await lines.next()
      assert(!n.done)
      if(n.value===value)return
    }
  }
  try{
    const page=await view(control,credentials)
    test.stdin.write("large\n")
    await line("delivered")
    await page.getByText("Final SHA-256",{exact:true}).waitFor()
    await page.getByText("1,073,741,824",{exact:true}).waitFor()
    assert(await page.locator("body").evaluate(b=>b.innerText.length)<5000)
    if(process.env.SHOTS)await page.screenshot({path:join(process.env.SHOTS,"gigabyte.png")})
    test.stdin.write("controls\n")
    await line("cancel")
    await page.getByRole("navigation").getByText("Runs",{exact:true}).click()
    await page.getByRole("button",{name:"Stop run"}).click()
    await line("settled")
    await page.close()
    test.stdin.write("done\n")
    assert.equal((await exit)[0],0)
  }finally{
    if(test.exitCode===null)test.kill("SIGTERM")
  }
}
async function chat(){
  const file=join(process.env.TMPDIR,"viewer-"+process.pid+".json")
  const task=spawn(exe,["run","examples/long-run.yaml","--observe",file],{stdio:["ignore","pipe","pipe"]})
  const exit=once(task,"exit")
  const stdout=createInterface(task.stdout)
  const answer=once(stdout,"line")
  const ready=createInterface(task.stderr)
  try{
    const info=JSON.parse((await once(ready,"line"))[0])
    const page=await view(info.observer,file)
    const traffic=page.locator("button.item")
    await page.getByText(/Latest 64 of /).waitFor()
    const n=await traffic.count()
    assert(n>0&&n<=16)
    const result=JSON.parse((await answer)[0])
    assert.equal(result.digest,"00373b7ec9a917174fc3465393df2b0ae6607082a53983ac147be0212aed6c6d")
    assert.equal(result.completed,10000)
    await page.getByText("Latest 64 of 10,000",{exact:true}).waitFor()
    await page.locator(".titlebar .badge").filter({hasText:"completed"}).waitFor()
    assert.equal(await page.getByText("Reconnecting",{exact:false}).count(),0)
    await page.getByText("Virtual · 406,750 ms",{exact:true}).waitFor()
    assert((await traffic.count())<=16)
    if(process.env.SHOTS)await page.screenshot({path:join(process.env.SHOTS,"long-chat.png")})
    await page.close()
    assert.equal((await exit)[0],0)
    assert(!existsSync(file))
  }finally{
    stdout.close()
    ready.close()
    if(task.exitCode===null)task.kill("SIGTERM")
  }
}
try{
  await large()
  await chat()
  assert.deepEqual(errors,[])
  console.log("Observed L03–L05: 1 GiB digest, browser stop, 10,000 turns, exact final digest, <=16 mounted rows, zero foreign browser requests")
}finally{await browser.close()}
