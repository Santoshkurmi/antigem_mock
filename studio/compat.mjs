import {launch,button,label} from "./harness.mjs"
import {chromium} from "playwright-core"
import http from "node:http"
import assert from "node:assert/strict"
import {once} from "node:events"

async function browserChecks(command,origin){
  const scope={service:"web",expected:1}
  const auth=await command("service-compat",{action:"compat_ticket",...scope})
  const address="https://127.0.0.1:"+auth.port
  const before=async()=> (await command("service-compat",{action:"compat_status"})).profiles[0].listener
  // A throwaway process accepts only the ephemeral fixture's public-key pin.
  const browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,args:[
    "--ignore-certificate-errors-spki-list="+auth.spki,"--disable-background-networking",
    "--disable-sync","--disable-component-update","--disable-default-apps","--no-first-run"]})
  try{
    const p=await browser.newPage()
    const seen=[]
    p.on("request",req=>seen.push(req.url()))
    await p.goto(origin)
    const fetchFrom=(path,method="GET",extra={})=>p.evaluate(async({url,secret,method,extra})=>{
      try{
        const r=await fetch(url,{method,redirect:"error",credentials:"include",cache:"no-store",
          headers:{Authorization:"Bearer "+secret,...extra}})
        return {status:r.status,body:await r.text(),range:r.headers.get("Content-Range"),etag:r.headers.get("ETag")}
      }catch(e){return {failed:e.name}}
    },{url:address+path,secret:auth.ticket,method,extra})
    const initial=await before()
    const report=await fetchFrom("/fixture","REPORT")
    assert.equal(report.status,200,"browser failed the extension request")
    assert.equal(report.body,"blue window")
    assert((await before()).finished>=initial.finished+2,"preflight did not reach the fixture")
    const part=await fetchFrom("/fixture","GET",{Range:"bytes=0-3"})
    assert.equal(part.status,206)
    assert.equal(part.body,"blue")
    assert.equal(part.range,"bytes 0-3/11")
    assert.equal((await fetchFrom("/fixture","GET",{"If-Match":'"old"'})).status,412)
    assert.equal((await fetchFrom("/redirect")).failed,"TypeError")
    assert(!seen.some(url=>!url.startsWith(origin+"/")&&!url.startsWith(address+"/")))
    assert.equal(seen.at(-1),address+"/redirect")
    const old=await before()
    assert(old.http2>=1)
    await p.goto("data:text/html,<title>opaque</title>")
    assert.equal((await fetchFrom("/fixture")).failed,"TypeError")
  }finally{await browser.close()}
}

await launch(async({open,command})=>{
  const local=http.createServer((_,res)=>{res.writeHead(200,{"Content-Type":"text/html"});res.end("<!doctype html><title>Offline test</title>")})
  local.listen(0,"127.0.0.1")
  await once(local,"listening")
  try{
    const p=await open()
    const click=name=>button(p,name).click()
    const text=s=>p.getByText(s,{exact:false}).first().waitFor()
    const field=name=>label(p,name)
    await field("Template").selectOption("compat")
    await click("Use template")
    await text("HTTP compatibility ·")
    await field("Response body").fill("blue window")
    await field("Response body").blur()
    await click("Review changes")
    await text("Review complete")
    await click("Activate")
    await text("Service active at revision 1")
    await click("Open HTTPS client")
    await field("Local browser port").fill(String(local.address().port))
    await click("Start HTTPS listener")
    await text("Certificate SHA-256")
    await browserChecks(command,"http://127.0.0.1:"+local.address().port)
    await field("Request method").selectOption("PROPFIND")
    await click("Send HTTPS request")
    await text("Status matched · HTTP 200")
    await text("blue window")
    await field("HTTP protocol").selectOption("http2")
    await click("First four bytes")
    await click("Send HTTPS request")
    await text("Status matched · HTTP 206")
    await field("Expected status").fill("201")
    await click("Send HTTPS request")
    await text("Status mismatch")
    await click("Stale validator")
    await click("Send HTTPS request")
    await text("Status matched · HTTP 412")
    await click("Refuse redirect")
    await click("Send HTTPS request")
    await text("Status matched · HTTP 307")
    for(const width of [880,390,320]){
      await p.setViewportSize({width,height:910})
      assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),"overflow "+width)
    }
    await click("Stop HTTPS listener")
    await button(p,"Start HTTPS listener").waitFor()
    console.log("M57F: pinned Chromium CORS, preflight, refusal, ALPN, byte range, HTTP editor and listener disposal passed")
  }finally{local.closeAllConnections();local.close()}
},["--services"])
