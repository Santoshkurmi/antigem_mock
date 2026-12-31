import {For,Index,Show,createSignal,onMount} from "solid-js"
import {every,errorText,label} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Dict} from "./service-types"
import type {EditorProps,ClientProps} from "./protocols"
type Rule={name:string;action:string;output?:string;body?:unknown;binary?:boolean;hold_ack?:boolean;exclude_sender?:boolean;schema?:unknown}
type Space={id:string;role:string;rooms:string[];events:Rule[]}
type Config={auth:string;namespaces:Space[];workflows?:Dict[];heartbeat_ms:number;timeout_ms:number;recovery_ms:number;capacity:number;replay:number}
type Engine={sid:string;run:string;actor:string;key_id:number;service:string;held:number;transport:string;queued:number;
  namespaces:{id:string;name:string;rooms:string[]}[]}
type Packet={seq:number;session:string;packet:string;event:string;namespace:string;bytes:number}
type View={revision:number;engines:Engine[];drained:string[];packets:Packet[];recoverable:number;acknowledgments:{id:number;state:string}[]}
type Answer={passed:boolean;acknowledgment:unknown;packet:string;transport:string}
const options=[["heartbeat_ms","Heartbeat (ms)"],["timeout_ms","Pong deadline (ms)"],["recovery_ms","Recovery (ms)"],["capacity","Queue capacity"],["replay","Retained events"]] as const
const path=(base:string,id:string)=>base+"/services/v1/"+id+"/socket.io/"
export function Editor(p:EditorProps){
  const config=()=>p.service.config as Config
  const [selected,select]=createSignal(0)
  const [event,name]=createSignal("status")
  const [action,operation]=createSignal("reply")
  const [output,notify]=createSignal("update")
  const [data,answer]=createSignal('{"ok":true}')
  const [schema,contract]=createSignal("")
  const [link,source]=createSignal(pretty(config()?.workflows??[]))
  const [channel,namespace]=createSignal("reports")
  const spaces=()=>config()?.namespaces??[]
  const current=()=>spaces()[selected()]
  function update(field:string,value:unknown){p.change({...config(),[field]:value})}
  function edit(fields:Partial<Space>){
    update("namespaces",spaces().map((v,i)=>i===selected()?{...v,...fields}:v))
  }
  function add(){
    try{
      const rule:Rule={name:event(),action:action()}
      if(current()?.events.some(v=>v.name===rule.name)){p.issue("This namespace already has that event.");return}
      if(action()==="reply")rule.body=JSON.parse(data())
      if(action()==="room"||action()==="broadcast")rule.output=output()
      if(schema())rule.schema=JSON.parse(schema())
      edit({events:[...(current()?.events??[]),rule]})
    }catch{p.issue("Check the event schema and reply JSON.")}
  }
  function applyLinks(){
    try{
      const v=JSON.parse(link())
      if(!Array.isArray(v))throw new Error()
      update("workflows",v)
    }catch{p.issue("Use a JSON array of workflow links.")}
  }
  return <Panel title="Socket.IO service" tools={<span class="tag">Protocol 5 · Engine.IO 4</span>}>
    <code class="svc-command">{path(p.base,p.service.id)}</code>
    <div class="two"><label>Service account<input value={config().auth} onChange={e=>update("auth",e.currentTarget.value)}/></label>
    <label>Namespace<select value={selected()} onChange={e=>select(+e.currentTarget.value)}><For each={spaces()}>{(v,i)=>
      <option value={i()}>{v.id==="root"?"/":"/"+v.id}</option>}</For></select></label></div>
    <Show when={current()}>{s=><>
      <div class="two"><label>Required role<input value={s().role} onChange={e=>edit({role:e.currentTarget.value})}/></label>
        <label>Allowed rooms<input value={s().rooms.join(", ")} onChange={e=>edit({rooms:e.currentTarget.value.split(",").map(v=>v.trim()).filter(Boolean)})}/></label></div>
      <Index each={s().events}>{(item,i)=><div class="svc-item">
        <div class="stretch"><b>{item().name}</b><small>{item().action} {item().output??""} {item().binary?"· binary":""} {item().hold_ack?"· hold ACK":""} {item().exclude_sender?"· exclude sender":""}</small>
          <Show when={item().schema}><details><summary>Input schema</summary><pre>{pretty(item().schema)}</pre></details></Show></div>
        <button class="bare" onClick={()=>edit({events:s().events.filter((_,n)=>n!==i)})}>Remove {item().name}</button>
      </div>}</Index>
      <details><summary>New event</summary><div class="stack">
        <div class="two"><label>Event name<input value={event()} onInput={e=>name(e.currentTarget.value)}/></label>
          <label>Action<select value={action()} onChange={e=>operation(e.currentTarget.value)}><For each={["reply","echo","join","leave","room","broadcast"]}>{v=><option>{v}</option>}</For></select></label></div>
        <Show when={action()==="reply"}><label>Reply JSON<textarea class="code-input" value={data()} onInput={e=>answer(e.currentTarget.value)}/></label></Show>
        <Show when={["room","broadcast"].includes(action())}><label>Output event<input value={output()} onInput={e=>notify(e.currentTarget.value)}/></label></Show>
        <label>Input contract<textarea class="code-input" placeholder="Optional JSON schema" value={schema()} onInput={e=>contract(e.currentTarget.value)}/></label>
        <button onClick={add}>Add event</button>
      </div></details>
    </>}</Show>
    <details><summary>Namespaces, queues and recovery</summary><div class="stack">
      <div class="cluster"><label class="stretch">New namespace<input value={channel()} onInput={e=>namespace(e.currentTarget.value)}/></label>
        <button class="client-align" disabled={!channel()||spaces().some(v=>v.id===channel())} onClick={()=>{
          const n=spaces().length;update("namespaces",[...spaces(),{id:channel(),role:"reader",rooms:[],events:[]}]);select(n)
        }}>Add namespace</button></div>
      <div class="two"><For each={options}>{([k,title])=><label>{title}<input type="number" value={config()[k]??""} onChange={e=>update(k,e.currentTarget.valueAsNumber)}/></label>}</For></div>
    </div></details>
    <details><summary>Committed workflow events</summary><div class="stack">
      <small>Link a workflow event from a service in this project to one namespace and room. Only committed changes emit.</small>
      <label>Workflow links<textarea class="code-input" rows="6" value={link()} onInput={e=>source(e.currentTarget.value)}/></label>
      <button onClick={applyLinks}>Apply workflow links</button>
    </div></details>
    <button class="primary" onClick={p.open}>Open Socket.IO client</button>
  </Panel>
}
export default function SocketIO(p:ClientProps){
  const services=()=>p.project.active?.services.filter(s=>s.kind==="socket_io")??[]
  const [index,select]=createSignal(0)
  const service=()=>services()[index()]!
  const spaces=()=>(service().config as Config).namespaces
  const [scope,space]=createSignal(0)
  const ns=()=>spaces()[scope()]!
  const [role,auth]=createSignal(ns().role)
  const [event,name]=createSignal(ns().events.find(v=>v.name==="echo")?.name??ns().events[0]?.name??"")
  const [value,set]=createSignal('{"quantity":3}')
  const [expected,expect]=createSignal("")
  const [key,grant]=createSignal(1)
  const [run,target]=createSignal("main")
  const [state,show]=createSignal<View>()
  const [result,display]=createSignal<Answer>()
  const [busy,lock]=createSignal(false)
  const [error,issue]=createSignal("")
  const [status,say]=createSignal("")
  const [sid,choose]=createSignal("")
  const [topic,send]=createSignal("notice")
  const [room,join]=createSignal("")
  const [except,exclude]=createSignal("")
  const [filter,view]=createSignal("All")
  const binary=()=>ns().events.find(v=>v.name===event())?.binary
  const engines=()=>state()?.engines.filter(v=>v.service===service().id)??[]
  const drained=()=>state()?.drained.includes(service().id)
  const base=()=>({service:service().id,namespace:ns().id,run:run()})
  const call=<T,>(op:string,v:Dict={})=>p.api.post<T>("service-io",{action:"io_"+op,...(op==="status"?{}:{expected:p.project.revision}),...v})
  const packets=()=>(state()?.packets??[]).filter(v=>filter()==="All"||!!v.event===(filter()==="Application")).slice(-32).reverse()
  async function refresh(){show(await call<View>("status"))}
  let loading=false
  async function tick(){
    if(busy()||loading)return
    loading=true
    try{await refresh()}catch(e){issue(errorText(e))}finally{loading=false}
  }
  onMount(()=>void tick());every(1100,()=>void tick())
  async function work(fn:()=>Promise<void>){
    lock(true);issue("");say("")
    try{await fn();await refresh()}catch(e){issue(e instanceof SyntaxError?"Check the JSON value.":errorText(e))}finally{lock(false)}
  }
  function reset(i:number){
    space(i);auth(ns().role);name(ns().events[0]?.name??"");choose("");display(undefined);join("")
  }
  async function probe(){
    display(undefined)
    display(await call("client",{probe:{...base(),event:event(),role:role(),key_id:key(),equals:expected()?JSON.parse(expected()):undefined,
      ...(binary()?{base64:value()}:{data:JSON.parse(value())})}}))
  }
  async function publish(ask:boolean){
    const opts={...base(),event:topic(),data:JSON.parse(value())}
    if(ask){
      const v=await call<{id:number}>("ask",{service:service().id,namespace:ns().id,event:topic(),data:opts.data,sid:sid(),equals:JSON.parse(expected())})
      say("Waiting for ACK "+v.id)
    }else{
      const v=await call<{accepted:number}>("send",{...opts,room:room()||undefined,exclude:except()||undefined})
      say("Accepted by "+v.accepted+" recipients")
    }
  }
  async function control(op:string,id?:string){
    show(await call<View>("control",{service:service().id,op,sid:id}))
  }
  return <div class="two">
    <div class="stack">
      <Panel title="Socket.IO client" tools={<span class="tag">WebSocket · EIO 4</span>}>
        <div class="two"><label>Service<select value={index()} onChange={e=>{select(+e.currentTarget.value);reset(0)}}><For each={services()}>{(v,i)=><option value={i()}>{v.id}</option>}</For></select></label>
          <label>Namespace<select value={scope()} onChange={e=>reset(+e.currentTarget.value)}><For each={spaces()}>{(v,i)=><option value={i()}>{v.id}</option>}</For></select></label></div>
        <code class="svc-command">{path(p.base,service().id)}</code>
        <div class="two"><label>Role<input value={role()} onInput={e=>auth(e.currentTarget.value)}/></label>
          <label>Service key ID<input type="number" min="1" value={key()} onInput={e=>grant(e.currentTarget.valueAsNumber)}/></label></div>
        <div class="two"><label>Socket run<input value={run()} onInput={e=>target(e.currentTarget.value)}/></label>
          <label>Event<select value={event()} onChange={e=>{name(e.currentTarget.value);set(binary()?"AAEC/w==":"{}");display(undefined)}}>
            <For each={ns().events}>{v=><option value={v.name}>{v.name}</option>}</For></select></label></div>
        <label>{binary()?"Binary base64":"Event data"}<textarea class="code-input" rows="4" value={value()} onInput={e=>set(e.currentTarget.value)}/></label>
        <label>Expected ACK<input class="code-input" placeholder="Optional JSON" value={expected()} onInput={e=>expect(e.currentTarget.value)}/></label>
        <button class="primary" disabled={busy()||drained()||!event()} onClick={()=>void work(probe)}>Emit and check</button>
        <small>Each check opens one local connection, awaits a reply and disconnects.</small>
        <Show when={error()}><p role="alert" class="warning">{error()}</p></Show>
        <Show when={result()}>{v=><div class="stack"><b class={v().passed?"svc-notice":"warning"}>{v().passed?"Acknowledgment passed":"Acknowledgment failed"} · {label(v().packet)}</b>
          <pre>{pretty(v().acknowledgment)}</pre></div>}</Show>
      </Panel>
      <Panel title="Send from server">
        <small>Uses the current event data. To request a reply, choose one engine and supply Expected ACK.</small>
        <div class="two"><label>Server event<input value={topic()} onInput={e=>send(e.currentTarget.value)}/></label>
          <label>Target room<select value={room()} onChange={e=>join(e.currentTarget.value)}><option value="">All in namespace</option>
            <For each={ns().rooms}>{v=><option>{v}</option>}</For></select></label></div>
        <label>Exclude socket ID<input value={except()} onInput={e=>exclude(e.currentTarget.value)}/></label>
        <button disabled={busy()||drained()} onClick={()=>void work(()=>publish(false))}>Publish event</button>
        <label>Connected engine<select value={sid()} onChange={e=>choose(e.currentTarget.value)}><option value="">Select engine</option>
          <For each={engines()}>{e=><option value={e.sid}>{e.actor} · {e.sid.slice(0,12)}</option>}</For></select></label>
        <button disabled={busy()||!sid()||!expected()} onClick={()=>void work(()=>publish(true))}>Request ACK</button>
        <Show when={status()}><small role="status">{status()}</small></Show>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="Connected engines" tools={<button disabled={busy()} onClick={()=>void work(()=>control(drained()?"resume":"drain"))}>{drained()?"Resume service":"Drain service"}</button>}>
        <small>{engines().length} connected · {state()?.recoverable??0} recoverable namespaces</small>
        <For each={engines()}>{v=><div class="client-record stack">
          <b>{v.actor} · {v.transport} · {v.queued} queued</b><code>{v.sid}</code>
          <For each={v.namespaces}>{n=><div><small>{n.name} · {n.rooms.join(", ")}</small><code>{n.id}</code></div>}</For>
          <div class="cluster"><button onClick={()=>void work(()=>control("disconnect",v.sid))}>Disconnect</button>
            <button disabled={!v.held} onClick={()=>void work(()=>control("release",v.sid))}>Release ACK</button></div>
        </div>}</For>
        <For each={state()?.acknowledgments.slice(-6)}>{v=><div class="pair"><b>ACK {v.id}</b><small>{v.state}</small></div>}</For>
      </Panel>
      <Panel title="Packet history" tools={<button onClick={()=>void tick()}>Refresh packets</button>}>
        <div class="svc-switch"><For each={["All","Transport","Application"]}>{v=><button aria-pressed={filter()===v} onClick={()=>view(v)}>{v}</button>}</For></div>
        <div class="client-outcomes"><Index each={packets()} fallback={<div class="svc-empty"><b>No packets yet</b><small>Connect an application or emit a test event.</small></div>}>{v=>
          <div class="client-record"><small>#{v().seq}</small><b>{label(v().packet)}</b><span>{v().namespace} {v().event}</span><code>{v().bytes} B</code></div>
        }</Index></div>
        <small>The trace retains packet metadata. Authentication and binary payloads stay out of the history.</small>
      </Panel>
    </div>
  </div>
}
