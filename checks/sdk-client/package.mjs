// Only run with the isolated supervisor's readiness record on stdin.
import assert from "node:assert/strict"
import {readFileSync} from "node:fs"
import {chromium} from "../../studio/node_modules/playwright-core/index.mjs"
import OpenAI from "openai"

const {data,control,credentials,instance}=JSON.parse(readFileSync(0,"utf8"))
for(const url of [data,control]){
  assert(/^http:\/\/127\.0\.0\.1:[0-9]+$/.test(url))
  const health=await fetch(url+"/health",{redirect:"error"})
  assert.equal((await health.json()).instance,instance)
}
assert.notEqual(data,control)
const {test}=JSON.parse(readFileSync(credentials,"utf8"))
const api=new OpenAI({apiKey:test,baseURL:data+"/openai/v1",timeout:8000,maxRetries:0})
const chat=await api.chat.completions.create({model:"demo-a",messages:[{role:"user",content:"Hello"}]})
assert.equal(chat.choices[0].message.content,"Hello, local client! 🌲")
assert.equal(chat.usage.total_tokens,7)
const browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,
  args:["--disable-background-networking","--disable-sync","--disable-component-update","--no-first-run"]})
try{
  const page=await browser.newPage()
  const errors=[]
  page.on("pageerror",()=>errors.push("page"))
  page.on("request",r=>{if(!r.url().startsWith(control+"/"))errors.push("network")})
  page.setDefaultTimeout(10000)
  await page.goto(control)
  const btn=name=>page.getByRole("button",{name,exact:true})
  await btn("Connect").waitFor()
  await page.locator("input[type=file]").setInputFiles(credentials)
  await btn("Pause").waitFor()
  await btn("Lock").click()
  await btn("Connect").waitFor()
  assert.deepEqual(errors,[])
  console.log("M48: packaged Chat SDK and Chromium login, lock and local requests passed")
}finally{
  await browser.close()
}
