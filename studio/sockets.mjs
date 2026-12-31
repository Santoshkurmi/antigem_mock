import assert from "node:assert/strict"
import {launch,button,label,screenshot} from "./harness.mjs"
await launch(async({open,data,test,command})=>{
  const page=await open()
  const click=name=>button(page,name).click()
  await label(page,"Template").selectOption("sockets")
  await click("Use template")
  await label(page,"Socket path").waitFor()
  assert.equal(await label(page,"Subprotocol").inputValue(),"shop-v1")
  await click("Review changes")
  await page.getByText(/Review complete/).waitFor()
  await click("Activate")
  await page.getByText(/active at revision 1/).waitFor()
  await click("Sockets")
  const client=await page.context().browser().newPage()
  client.setDefaultTimeout(5500)
  let other=0
  client.on("request",r=>{if(!r.url().startsWith(data+"/")||r.url().includes(test))other++})
  await client.goto(data+"/health")
  const path=data.replace(/^http/,"ws")+"/services/v1/updates/events"
  async function connect(resume){
    return client.evaluate(async({path,test,resume})=>{
      window.inbox=[]
      const peer=new WebSocket(path,["shop-v1",test,...(resume?["resume."+resume+".0"]:[])])
      peer.binaryType="arraybuffer"
      window.peer=peer
      return await new Promise((resolve,reject)=>{
        const timer=setTimeout(()=>reject(Error("WebSocket timed out")),4000)
        peer.onerror=()=>reject(Error("Local WebSocket error"))
        peer.onclose=event=>window.closedCode=event.code
        peer.onmessage=e=>{
          const v=typeof e.data==="string"?(e.data.startsWith("{")?JSON.parse(e.data):e.data):Array.from(new Uint8Array(e.data))
          window.inbox.push(v)
          if(window.inbox.length===1){clearTimeout(timer);resolve({protocol:peer.protocol,record:v})}
        }
      })
    },{path,test,resume})
  }
  const send=body=>client.evaluate(v=>window.peer.send(JSON.stringify(v)),body)
  const wait=async n=>{
    await client.waitForFunction(n=>window.inbox.length>n,n)
    return client.evaluate(i=>window.inbox[i],n)
  }
  const first=await connect()
  assert.equal(first.protocol,"shop-v1")
  assert.equal(first.record.type,"connected")
  await send({op:"subscribe",room:"orders"})
  assert.equal((await wait(1)).type,"subscribed")
  await client.evaluate(()=>window.peer.send(new Uint8Array([0,2,255])))
  assert.deepEqual(await wait(2),[0,2,255])
  await page.getByText("1 connected").waitFor()
  await label(page,"Recipient").selectOption("room:orders")
  await label(page,"Hold").check()
  await click("Send event")
  await button(page,"Replace and send").waitFor()
  assert.equal(await client.evaluate(()=>window.inbox.length),3)
  await label(page,"Message data").fill('{"state":"delivered"}')
  await screenshot(page,"socket-control")
  await click("Replace and send")
  const record=await wait(3)
  assert.equal(record.data.state,"delivered")
  await client.evaluate(()=>window.peer.close())
  await page.getByText("Resumable").waitFor()
  const next=await connect(first.record.session)
  assert.equal(next.record.type,"resumed")
  assert.deepEqual(await wait(1),record)
  await send({op:"ack",sequence:1})
  assert.equal((await wait(2)).type,"acknowledged")
  await button(page,"Revoke orders").waitFor()
  await click("Revoke orders")
  await page.getByText("Socket command accepted.").waitFor()
  await send({op:"subscribe",room:"orders"})
  assert.equal((await wait(3)).code,"room_denied")
  await click("Close socket")
  await client.waitForFunction(()=>window.closedCode===1000)
  assert.equal(other,0)
  const timeline=await command("services",{action:"socket_status"})
  assert(!JSON.stringify(timeline).includes("delivered")&&!JSON.stringify(timeline).includes(test))
  await client.close()
  for(const width of [320,390,810,1280]){
    await page.setViewportSize({width,height:820})
    assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),String(width))
  }
  console.log("M53: Chromium WS handshake, subscription, binary echo, held edit, resume, ack, revocation and close passed")
},["--services"])
