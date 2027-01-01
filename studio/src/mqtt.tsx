import {createMemo,createSignal,For,onMount,Show} from "solid-js"
import {errorText,every} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {ClientProps,EditorProps} from "./protocols"

type Rule={tenant:string;id:string;simulated?:boolean;publish:string[];subscribe:string[]}
type Tenant={snapshot:boolean;retained:string[];sessions:{device:string;online:boolean;pending:number;filters:Record<string,number>}[]
  events:{seq:number;device:string;event:string;topic:string;bytes:number}[]}
type Broker={service:string;port:number;tenants:Record<string,Tenant>}
type Ticket={username:string;password:string;client_id:string}
type Check={passed:boolean;results:unknown[]}
const demo=(qos:number)=>pretty([
  {op:"publish",at_ms:0,topic:"weather/lab",text:"21 C",qos},
  {op:"expect",topic:"weather/lab",text:"21 C",qos}
])

export function Editor(p:EditorProps) {
  const config=()=>p.service.config!
  const [source,setSource]=createSignal("")
  function save(){
    try{
      const devices=JSON.parse(source())
      if(!Array.isArray(devices)||!devices.length||devices.some(v=>!v||typeof v.id!=="string"||typeof v.tenant!=="string"||!Array.isArray(v.publish)||!Array.isArray(v.subscribe)))throw Error()
      p.change({...config(),devices})
      setSource("")
      p.issue("")
    }catch{p.issue("Enter a list of devices with IDs, tenants and topic roots.")}
  }
  return <Panel title="MQTT broker" tools={<span class="tag">3.1.1 · Loopback</span>}>
    <p>Devices can read or publish only under their listed topic roots. Mark a device as simulated to play a timeline here.</p>
    <label>Session expiry in seconds<input type="number" min="1" max="3600" value={Number(config().session_seconds)}
      onChange={e=>p.change({...config(),session_seconds:e.currentTarget.valueAsNumber})}/></label>
    <label>Device policies<textarea rows="10" value={source()||pretty(config().devices)} onInput={e=>setSource(e.currentTarget.value)}/></label>
    <div class="cluster">
      <button disabled={!source()} onClick={save}>Apply policies</button>
      <button onClick={p.open}>Open MQTT client</button>
    </div>
    <p>Review and activate the design first. Start the broker separately in the client. Quality of service levels 0 and 1 are available.</p>
  </Panel>
}

export default function MQTT(p:ClientProps){
  const services=()=>p.project.active?.services.filter(v=>v.kind==="mqtt")??[]
  const [service,setService]=createSignal(services()[0]!.id)
  const rules=()=>services().find(v=>v.id===service())?.config?.devices as Rule[]|undefined
  const [tenant,setTenant]=createSignal(rules()?.[0]?.tenant??"")
  const devices=(sim:boolean)=>(rules()??[]).filter(v=>v.tenant===tenant()&&!!v.simulated===sim)
  const [local,setLocal]=createSignal(""),[remote,setRemote]=createSignal("")
  const [brokers,setBrokers]=createSignal<Broker[]>([])
  const current=()=>brokers().find(b=>b.service===service())
  const active=()=>current()?.tenants[tenant()]
  const [busy,setBusy]=createSignal(false),[issue,setIssue]=createSignal("")
  const [ticket,setTicket]=createSignal<Ticket>()
  const [key,setKey]=createSignal(1)
  const [check,setCheck]=createSignal<Check>(),[filter,setFilter]=createSignal("weather/+")
  const [steps,setSteps]=createSignal(demo(1))
  const [confirm,setConfirm]=createSignal("")
  const [notice,setNotice]=createSignal("")
  const topics=createMemo(()=>{
    const names=new Set([...(active()?.retained??[]),...(active()?.events??[]).map(e=>e.topic).filter(Boolean)])
    return [...new Set([...names].map(v=>v.split("/")[0]!))].sort().map(root=>({root,names:[...names].filter(n=>n.split("/")[0]===root).sort()}))
  })
  function clear(){setConfirm("");setTicket();setCheck();setIssue("");setNotice("");setLocal("");setRemote("")}
  const post=<T,>(action:string,args:object={})=>p.api.post<T>("service-mqtt",{action:"mqtt_"+action,
    ...(action==="status"?{}:{service:service(),expected:p.project.revision}),
    ...(["status","start","stop"].includes(action)?{}:{tenant:tenant()}),...args})
  let sequence=0
  async function refresh(){
    const n=++sequence
    try{
      const v=await post<{brokers:Broker[]}>("status")
      if(n===sequence){const port=current()?.port;setBrokers(v.brokers);if(port!==current()?.port)setTicket()}
    }catch(e){if(n===sequence)setIssue(errorText(e))}
  }
  onMount(()=>void refresh())
  every(1000,()=>{if(!busy())void refresh()})
  async function run(action:string){
    if(["restore","purge"].includes(action)&&confirm()!==action){setConfirm(action);return}
    ++sequence;setBusy(true);setIssue("");setNotice("");setTicket();setCheck();setConfirm("")
    try{
      if(action==="play")setCheck(await post<Check>(action,{device:local()||devices(true)[0]?.id,filter:filter()||undefined,steps:JSON.parse(steps())}))
      else if(action==="ticket"){
        const v=await post<Ticket>(action,{device:remote()||devices(false)[0]?.id})
        setTicket(v)
        setTimeout(()=>{if(ticket()===v)setTicket()},30000)
      }else{
        await post(action,action==="start"?{key_id:key()}:{})
        setNotice(({snapshot:"Snapshot saved",restore:"Tenant restored",purge:"Tenant purged",stop:"Broker stopped",start:"Broker started"} as Record<string,string>)[action]??"")
      }
      await refresh()
    }catch(e){setIssue(e instanceof SyntaxError?"Enter a JSON array of timeline steps.":errorText(e))}
    finally{setBusy(false)}
  }
  return <div class="two">
    <div class="stack">
      <Panel title="Local MQTT" tools={<span class="tag">{current()?"Running":"Stopped"}</span>}>
        <label>Broker service<select disabled={busy()} onChange={e=>{setService(e.currentTarget.value);setTenant(rules()?.[0]?.tenant??"");clear()}}>
          <For each={services()}>{v=><option value={v.id}>{v.id}</option>}</For>
        </select></label>
        <Show when={current()} fallback={<>
          <label>Service key ID<input type="number" min="1" value={key()} onInput={e=>setKey(e.currentTarget.valueAsNumber)}/></label>
          <button class="primary" disabled={busy()} onClick={()=>void run("start")}>Start broker</button>
        </>}>{b=><>
          <code class="svc-command">127.0.0.1:{b().port}</code>
          <label>Device tenant<select disabled={busy()} value={tenant()} onChange={e=>{setTenant(e.currentTarget.value);clear()}}>
            <For each={Object.keys(b().tenants)}>{v=><option>{v}</option>}</For>
          </select></label>
          <button disabled={busy()} onClick={()=>void run("stop")}>Stop broker</button>
          <p>Stopping closes all connections and clears snapshots.</p>
          <Show when={devices(false).length>0}><details>
            <summary>Connect a local device</summary>
            <label>Physical client ID<select disabled={busy()} onChange={e=>{setRemote(e.currentTarget.value);setTicket()}}>
              <For each={devices(false)}>{d=><option>{d.id}</option>}</For>
            </select></label>
            <button disabled={busy()} onClick={()=>void run("ticket")}>Show private login</button>
            <Show when={ticket()}>{t=><><p>Use {t().client_id} with username {t().username}. This password is hidden again after 30 seconds. Purge the tenant to revoke it.</p>
              <code class="svc-command">{t().password}</code><button onClick={()=>setTicket()}>Hide login</button></>}</Show>
          </details></Show>
        </>}</Show>
        <Show when={notice()}><p role="status">{notice()}</p></Show>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
      <Show when={current()&&devices(true).length>0}>
        <Panel title="Device timeline">
          <label>Simulated device<select disabled={busy()} onChange={e=>{setLocal(e.currentTarget.value);setCheck()}}>
            <For each={devices(true)}>{d=><option>{d.id}</option>}</For>
          </select></label>
          <label>Topic filter<input value={filter()} onInput={e=>{setFilter(e.currentTarget.value);setCheck()}}/></label>
          <div class="cluster"><For each={[0,1]}>{q=><button disabled={busy()} onClick={()=>{setSteps(demo(q));setCheck()}}>Example QoS {q}</button>}</For></div>
          <label>Timeline steps<textarea rows="12" disabled={busy()} value={steps()} onInput={e=>{setSteps(e.currentTarget.value);setCheck()}}/></label>
          <button class="primary" disabled={busy()} onClick={()=>void run("play")}>Play timeline</button>
          <Show when={check()}>{c=><><strong role="status">{c().passed?"Deliveries matched":"Delivery check failed"}</strong><pre>{pretty(c().results)}</pre></>}</Show>
        </Panel>
      </Show>
    </div>
    <div class="stack">
      <Show when={active()} fallback={<Panel title="Topic tree"><p>Start a broker to inspect its sessions and publications.</p></Panel>}>{t=><>
        <Panel title="Topic tree">
          <For each={topics()} fallback={<p>No publications yet.</p>}>{group=><details open><summary>{group.root}</summary>
            <For each={group.names}>{name=><div class="svc-item break">{name} {t().retained.includes(name)?"· retained":""}</div>}</For>
          </details>}</For>
          <For each={t().sessions}>{s=><div class="svc-item break">{s.device} · {s.online?"online":"offline"} · {s.pending} waiting
            <For each={Object.keys(s.filters)}>{k=><code>{k}</code>}</For></div>}</For>
        </Panel>
        <Panel title="Tenant data">
          <p>{tenant()} · {t().snapshot?"Snapshot available":"No snapshot"}. Purge and restore close this tenant’s sessions and revoke its logins.</p>
          <div class="cluster">
            <button disabled={busy()} onClick={()=>void run("snapshot")}>Save snapshot</button>
            <button disabled={busy()} onClick={()=>void run("purge")}>{confirm()==="purge"?"Confirm purge":"Purge tenant"}</button>
            <button disabled={busy()||!t().snapshot} onClick={()=>void run("restore")}>{confirm()==="restore"?"Confirm restore":"Restore tenant"}</button>
          </div>
        </Panel>
        <Panel title="Publish and delivery log">
          <For each={t().events.toReversed()}>{e=><div class="line cluster break"><code>#{e.seq}</code><b>{e.device}</b><span>{e.event}</span><span>{e.topic}</span></div>}</For>
        </Panel>
      </>}</Show>
    </div>
  </div>
}
