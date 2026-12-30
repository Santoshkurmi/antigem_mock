import {chromium} from "playwright-core"
import assert from "node:assert/strict"
import {createInterface} from "node:readline"

const [control, credentials, count] = process.argv.slice(2)
assert(/^http:\/\/127\.0\.0\.1:[0-9]+$/.test(control))
const args = ["--disable-background-networking", "--disable-sync", "--disable-component-update",
  "--disable-default-apps", "--disable-domain-reliability", "--no-first-run"]
const browser = await chromium.launch({executablePath:process.env.CHROMIUM, args, headless:true})
const input = createInterface(process.stdin)[Symbol.asyncIterator]()
try {
  const page = await browser.newPage({viewport:{width:1360, height:860}})
  const errors = []
  page.on("pageerror", e=>errors.push(e.name))
  page.on("request", r=>{if(!r.url().startsWith(control+"/")) errors.push("off-origin")})
  page.setDefaultTimeout(8000)
  const devtools = await page.context().newCDPSession(page)
  await devtools.send("Performance.enable")
  const sample = async()=>Object.fromEntries((await devtools.send("Performance.getMetrics"))
    .metrics.map(m=>[m.name,m.value]))
  const start = performance.now()
  await page.goto(control)
  await page.locator("input[type=file]").setInputFiles(credentials)
  await page.getByRole("button",{name:"Pause",exact:true}).waitFor()
  const ready_ms = performance.now()-start
  const initial = await sample()
  console.log("ready")
  assert.equal((await input.next()).value,"done")
  const finish = performance.now()
  await page.getByText("Latest "+count+" of "+count,{exact:true}).waitFor()
  await page.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true)))))
  const visible_ms = performance.now()-finish
  const last = await sample()
  const cost = k=>1000*(last[k]-initial[k])
  const rows = await page.locator("button.item").count()
  assert(rows>0 && rows<=16)
  assert.deepEqual(errors,[])
  console.log(JSON.stringify({browser:browser.version(),ready_ms,visible_ms,rows,
    heap_bytes:last.JSHeapUsedSize,script_ms:cost("ScriptDuration"),layout_ms:cost("LayoutDuration"),
    style_ms:cost("RecalcStyleDuration"),tasks_ms:cost("TaskDuration")}))
} finally {
  await browser.close()
  await input.return()
}
