// The upstream Socket.IO client owns framing, polling, upgrades and recovery.
import assert from "node:assert/strict"
import {spawn} from "node:child_process"
import {once} from "node:events"
import {readFile} from "node:fs/promises"
import {createInterface} from "node:readline"
import {setTimeout as wait} from "node:timers/promises"
import {Manager} from "socket.io-client"

const server=spawn(process.argv[2],["serve","--services","--service-storage","memory"],{stdio:["ignore","pipe","inherit"]})
const shutdown=once(server,"exit")
const lines=createInterface(server.stdout)
const managers=[]
async function until(read,test){
  for(let n=0;n<240;n++){const v=await read();if(test(v))return v;await wait(15)}
  throw Error("state timeout")
}
function event(socket,name,ms=5000){
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error("missing "+name)),ms)
    socket.once(name,(...args)=>{clearTimeout(timer);resolve(args)})
  })
}
function connect(socket){
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error("connect timeout")),6000)
    socket.once("connect",()=>{clearTimeout(timer);resolve(socket)})
    socket.once("connect_error",err=>{clearTimeout(timer);reject(Error(err.message))})
    socket.connect()
  })
}
const ack=(s,name,data)=>s.timeout(3000).emitWithAck(name,data)
try{
  const info=JSON.parse((await once(lines,"line"))[0])
  const keys=JSON.parse(await readFile(info.credentials))
  const owner={Authorization:"Bearer "+keys.owner,"content-type":"application/json"}
  const post=async(path,body,expected=200)=>{
    const response=await fetch(info.control+"/control/v1/"+path,{method:"POST",headers:owner,body:JSON.stringify(body)})
    const data=await response.json()
    assert.equal(response.status,expected,data.error?.code||path)
    return data
  }
  const op=(action,opts={},status)=>post("service-io",{action:"io_"+action,...opts},status)
  const project=JSON.parse(await readFile("examples/service-socketio.json"))
  const config=project.services[0].config
  config.workflows=[{service:"shop",event:"order_created",namespace:"root",room:"north",output:"sold",
    schema:{type:"object",required:["order","total_cents"]}}]
  project.services.push(JSON.parse(await readFile("examples/service-flow.json")).services[0])
  const preview=await post("services",{action:"preview",expected:0,project})
  await post("services",{action:"activate",expected:0,project,reviewed:preview.review})
  const ctrl=(opName,options={})=>op("control",{expected:1,service:"events",op:opName,...options})
  function create(actor,transports){
    const client=new Manager(info.data,{path:"/services/v1/events/socket.io",autoConnect:false,timeout:4000,
      reconnection:false,transports,extraHeaders:{Authorization:"Bearer "+keys.test,"X-Mock-Actor":actor}})
    managers.push(client)
    return client
  }
  const root=m=>m.socket("/",{auth:{role:"buyer"}})
  const m=create("alpha",["polling","websocket"])
  const a=root(m)
  const staff=m.socket("/staff",{auth:{role:"agent"}})
  const ready=event(a,"ready")
  await Promise.all([connect(a),connect(staff)])
  await ready
  await until(()=>m.engine.transport.name,n=>n==="websocket")
  const nm=create("beta",["polling"]),b=root(nm)
  const cm=create("gamma",["websocket"]),c=root(cm)
  await Promise.all([connect(b),connect(c)])
  assert.equal(nm.engine.transport.name,"polling")
  assert.deepEqual(await ack(staff,"inventory",{}),{available:true})
  await assert.rejects(connect(create("rejected",["websocket"]).socket("/staff",{auth:{role:"buyer"}})),/namespace_denied/)
  assert.deepEqual(await ack(a,"echo",{n:1}),{n:1})
  assert.deepEqual(await ack(a,"subscribe","forbidden"),{error:"room_denied"})
  for(const [peer,room] of [[a,"north"],[b,"north"],[c,"south"]]){
    assert.deepEqual(await ack(peer,"subscribe",room),{ok:true,room})
  }
  for(const peer of [a,b]){
    const bins=[Buffer.from([0,1,255,90]),Buffer.from([104,105])]
    const echoed=await ack(peer,"picture",bins)
    assert.deepEqual(echoed,bins)
  }
  let sentBack=0,leaked=0
  a.on("news",()=>sentBack++)
  c.on("news",()=>leaked++)
  assert.equal((await ack(a,"announce",{room:"south",message:"deny"})).error,"room_denied")
  assert.equal((await ack(a,"announce",{room:"north"})).error,"invalid_event")
  const notice=event(b,"news")
  assert.equal((await ack(a,"announce",{room:"north",message:"synthetic"})).recipients,1)
  assert.equal((await notice)[0].message,"synthetic")
  assert.equal(sentBack+leaked,0)
  a.on("confirm",(v,reply)=>reply({received:v.index}))
  for(const [n,state] of [[1,"passed"],[2,"failed"]]){
    const id=(await op("ask",{expected:1,service:"events",sid:m.engine.id,namespace:"root",event:"confirm",data:{index:n},equals:{received:1}})).id
    await until(()=>op("status"),v=>v.acknowledgments.some(r=>r.id===id&&r.state===state))
  }
  const purchase=event(a,"sold")
  let sold=0
  a.on("sold",()=>sold++)
  const order=()=>fetch(info.data+"/services/v1/shop/api/orders",{method:"POST",
    headers:{Authorization:"Bearer "+keys.test,"content-type":"application/json","idempotency-key":"order1"},
    body:JSON.stringify({items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"})})
  assert.equal((await order()).status,201)
  assert.equal((await purchase)[0].total_cents,1120)
  assert.equal((await order()).status,201)
  let effects=0
  b.on("purchase",()=>effects++)
  const data={room:"north",request:"buy1"}
  const original=a.id
  const originalEngine=m.engine.id
  const pending=ack(a,"submit",data).then(()=>false,()=>true)
  await until(()=>op("status"),v=>v.engines.some(e=>e.sid===originalEngine&&e.held===1))
  await until(()=>effects,n=>n===1)
  const disconnected=event(a,"disconnect")
  await ctrl("disconnect",{sid:originalEngine})
  await disconnected
  assert(await pending)
  const offline=await op("send",{service:"events",expected:1,namespace:"root",event:"missed",room:"north",exclude:b.id,data:{n:27}})
  assert.equal(offline.accepted,1)
  const missing=event(a,"missed")
  await connect(a)
  assert(a.recovered&&a.id===original)
  assert.equal((await missing)[0].n,27)
  assert.equal((await ack(a,"submit",data)).ok,true)
  assert.equal((await ack(a,"submit",{...data,alternate:true})).error,"request_conflict")
  await wait(50)
  assert.equal(effects,1)
  assert.equal(sold,1)
  const hold=ack(a,"submit",{...data,request:"buy2"})
  await until(()=>op("status"),v=>v.engines.some(e=>e.held===1))
  await ctrl("release",{sid:m.engine.id})
  assert.equal((await hold).ok,true)
  await wait(720)
  const final=await op("status")
  for(const kind of ["open","probe","upgrade","binary_event","binary","pong","workflow"]){
    assert(final.packets.some(e=>e.packet===kind),kind)
  }
  assert(!JSON.stringify(final).includes("synthetic"))
  assert.equal(final.engines.filter(v=>v.transport==="polling").length,1)
  const result=await op("client",{expected:1,probe:{service:"events",namespace:"root",role:"buyer",event:"picture",base64:"AAH/"}})
  assert.deepEqual(result.acknowledgment,{base64:"AAH/",bytes:3})
  const drained=await ctrl("drain")
  assert.equal(drained.engines.length+drained.recoverable,0)
  await ctrl("resume")
  console.log("M57: Socket.IO 4.8.4 polling, direct WebSocket, upgrade, two namespaces, binary echoes, rooms, heartbeat, flow, lost ack and recovery passed")
}finally{
  for(const manager of managers)manager.engine?.close()
  lines.close()
  if(server.exitCode===null)server.kill("SIGTERM")
  await shutdown
}
