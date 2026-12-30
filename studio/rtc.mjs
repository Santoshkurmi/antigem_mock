// Independent two-peer transport check, only in the offline namespace.
// No microphone, signaling server, STUN/TURN service or public candidates.
import http from "node:http"
import assert from "node:assert/strict"
import {chromium} from "playwright-core"
import {networkInterfaces} from "node:os"

assert(Object.values(networkInterfaces()).flat().every(i=>i.internal),"loopback-only namespace required")
const signalPage=http.createServer((req,res)=>{res.writeHead(200,{"Content-Type":"text/html","Cache-Control":"no-store"});res.end("<!doctype html><title>RTC peer</title>")})
await new Promise(resolve=>signalPage.listen(0,"127.0.0.1",resolve))
const address="http://127.0.0.1:"+signalPage.address().port
const browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,args:[
  "--use-fake-device-for-media-stream","--allow-loopback-in-peer-connection","--disable-features=WebRtcHideLocalIpsWithMdns",
  "--disable-background-networking","--disable-sync","--disable-component-update",
  "--disable-default-apps","--autoplay-policy=no-user-gesture-required"]})
try{
  const page=await browser.newPage()
  await page.context().grantPermissions(["microphone"],{origin:address})
  await page.goto(address)
  const requests=[]
  page.on("request",r=>requests.push(r.url()))
  const result=await page.evaluate(async()=>{
    const config={iceServers:[],bundlePolicy:"max-bundle",iceCandidatePoolSize:0}
    const caller=new RTCPeerConnection(config),peer=new RTCPeerConnection(config)
    const ctx=new AudioContext({sampleRate:48000})
    const audio=ctx.createMediaStreamDestination()
    const signal=ctx.createBufferSource()
    signal.buffer=ctx.createBuffer(1,960,48000)
    signal.buffer.getChannelData(0)[0]=0.25
    signal.loop=true
    signal.connect(audio)
    caller.addTrack(audio.stream.getAudioTracks()[0],audio.stream)
    let remote
    peer.ontrack=e=>{remote=e.track}
    const channel=caller.createDataChannel("events",{ordered:true})
    const result=new Promise((resolve,reject)=>{
      const deadline=setTimeout(()=>reject(Error("peer timeout")),10000)
      peer.ondatachannel=({channel:c})=>{
        c.onmessage=msg=>{
          const data=JSON.parse(msg.data)
          if(data.event_type!=="interaction.update"||c.label!=="events")return reject(Error("unexpected control event"))
          c.send(JSON.stringify({event_type:"interaction.updated",id:data.id}))
        }
      }
      channel.onopen=()=>channel.send(JSON.stringify({event_type:"interaction.update",id:"dialog-1"}))
      channel.onmessage=e=>{clearTimeout(deadline);resolve(JSON.parse(e.data))}
    })
    const candidates=[]
    async function gather(connection,description){
      await connection.setLocalDescription(description)
      if(connection.iceGatheringState!=="complete"){
        await new Promise((resolve,reject)=>{
          const timeout=setTimeout(()=>reject(Error("ICE timeout")),5000)
          connection.onicegatheringstatechange=()=>{
            if(connection.iceGatheringState==="complete"){clearTimeout(timeout);resolve()}
          }
        })
      }
      const sdp=connection.localDescription
      const rows=sdp.sdp.split(/\r?\n/).filter(l=>l.startsWith("a=candidate:"))
      if(!rows.length||!rows.every(row=>["127.0.0.1","::1"].includes(row.split(" ")[4])&&row.includes(" typ host")))throw Error("unexpected candidate")
      candidates.push(rows.length)
      return sdp
    }
    try{
      await ctx.resume()
      signal.start()
      await peer.setRemoteDescription(await gather(caller,await caller.createOffer()))
      await caller.setRemoteDescription(await gather(peer,await peer.createAnswer()))
      const ack=await result
      for(let attempt=0;attempt<50;attempt++){
        const stats=[...(await peer.getStats()).values()]
        const inbound=stats.find(s=>s.type==="inbound-rtp"&&s.kind==="audio"&&s.packetsReceived>=3)
        if(inbound){
          const codec=stats.find(s=>s.id===inbound.codecId)
          return {ack,candidates,audio:remote.kind,codec:codec.mimeType,rate:codec.clockRate,packets:inbound.packetsReceived}
        }
        await new Promise(resolve=>setTimeout(resolve,100))
      }
      throw Error("no RTP")
    }finally{
      signal.stop()
      for(const track of audio.stream.getTracks())track.stop()
      remote?.stop()
      channel.close()
      peer.close()
      caller.close()
      await ctx.close()
    }
  })
  assert.deepEqual(result.ack,{event_type:"interaction.updated",id:"dialog-1"})
  assert.equal(result.audio,"audio")
  assert.equal(result.codec.toLowerCase(),"audio/opus")
  assert.equal(result.rate,48000)
  assert(result.packets>=3&&result.candidates.length===2)
  assert.deepEqual(requests,[])
  console.log("M41: isolated browser WebRTC, host-only ICE, ordered events, Opus 48000 Hz and clean shutdown passed")
}finally{signalPage.close();await browser.close()}
