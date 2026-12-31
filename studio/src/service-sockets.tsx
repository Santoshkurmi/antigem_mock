import {For,Index,Show,createMemo,createSignal,onMount} from "solid-js"
import {every,type Api} from "./api"
import {pretty} from "./doc"
import {Panel} from "./sections"
import type {Dict,Profile,Task,View} from "./service-types"

type Config={path:string;protocol:string;auth:string;rooms:string[];capacity:number;window:number;replay:number;heartbeat_ms:number;ttl_ms:number;binary:boolean;rules:Dict[]}
type Pending={id:string;event:string;room?:string;bytes:number;due_ms:number;held:boolean}
type Session={service:string;session:string;connected:boolean;rooms:string[];expires_ms:number;sequence:number;ack:number;queued:Pending[]}
type Event={at_ms:number;session:string;direction:string;event:string;bytes:number;id?:string}
type State={sessions:Session[];timeline:Event[]}
const endpoint=(host:string,s:Profile)=>host.replace(/^http:/,"ws:")+"/services/v1/"+s.id+String(s.config?.path??"")
function parse(raw:string){try{return JSON.parse(raw)}catch{return raw}}
export function SocketEditor(p:{service:Profile;base:string;change:(v:Dict)=>void;issue:(s:string)=>void;show:()=>void}){
  const config=()=>p.service.config as Config
  const [event,name]=createSignal("notify")
  const [target,setTarget]=createSignal("sender")
  const [data,setData]=createSignal('{"ok":true}')
  const update=(key:string,value:unknown)=>p.change({...config(),[key]:value})
  return <Panel title="WebSocket service" tools={<span class="tag">WS</span>}>
    <code class="svc-command">{endpoint(p.base,p.service)}</code>
    <div class="svc-fields">
      <label>Socket path<input value={config().path} onInput={e=>update("path",e.currentTarget.value)}/></label>
      <label>Subprotocol<input value={config().protocol} onInput={e=>update("protocol",e.currentTarget.value)}/></label>
      <label>Socket key label<input value={config().auth} onInput={e=>update("auth",e.currentTarget.value)}/></label>
    </div>
    <label>Rooms<input value={config().rooms.join(", ")} onChange={e=>update("rooms",e.currentTarget.value.split(",").map(v=>v.trim()).filter(Boolean))}/></label>
    <div class="svc-fields"><For each={[["window","Unacknowledged"],["replay","Replay window"],["capacity","Queue limit"],["heartbeat_ms","Heartbeat (ms)"],["ttl_ms","Session TTL (ms)"]] as const}>
      {([key,label])=><label>{label}<input type="number" value={config()[key]??""} onChange={e=>update(key,e.currentTarget.valueAsNumber)}/></label>}</For>
      <label class="svc-check"><input type="checkbox" checked={config().binary} onChange={e=>update("binary",e.currentTarget.checked)}/>Binary echo</label>
    </div>
    <Index each={config().rules??[]}>{(r,i)=><div class="svc-flow">
      <span>{String(r().event)}</span><i>→</i><span>{String(r().output)}</span><i>→</i><span>{String(r().target??"sender")}</span>
      <button class="bare" onClick={()=>update("rules",config().rules.filter((_,k)=>k!==i))}>Remove {String(r().event)}</button>
    </div>}</Index>
    <details class="svc-fold"><summary>Add event rule</summary><div class="stack">
      <div class="db-edit">
        <label>Incoming event<input value={event()} onInput={e=>name(e.currentTarget.value)}/></label>
        <label>Deliver to<select value={target()} onChange={e=>setTarget(e.currentTarget.value)}><option>sender</option><option>room</option><option>broadcast</option></select></label>
      </div>
      <label>Reply data<textarea value={data()} onInput={e=>setData(e.currentTarget.value)}/></label>
      <button onClick={()=>{
        if(!event()||config().rules?.some(r=>r.event===event())){p.issue("Choose a unique event name.");return}
        update("rules",[...(config().rules??[]),{event:event(),output:event()+"_reply",target:target(),data:parse(data())}])
      }}>Add socket rule</button>
    </div></details>
    <button class="primary" onClick={p.show}>View connections</button>
  </Panel>
}
export function SocketConsole(p:{api:Api;base:string;view:View;work:Task;start:()=>void;notice:(s:string)=>void}){
  const [state,setState]=createSignal<State>()
  const services=()=>p.view.active?.services.filter(s=>s.kind==="socket")??[]
  const [selected,set]=createSignal(services()[0]?.id??"")
  const profile=createMemo(()=>services().find(s=>s.id===selected()))
  const [target,to]=createSignal("all")
  const [event,name]=createSignal("update")
  const [message,text]=createSignal('{"state":"ready"}')
  const [delay,ms]=createSignal(0)
  const [hold,pause]=createSignal(false)
  const [dup,twice]=createSignal(false)
  const [drop,lose]=createSignal(false)
  const sessions=()=>state()?.sessions.filter(s=>s.service===selected())??[]
  const scope=()=>target().startsWith("room:")?{room:target().slice(5)}:target()==="all"?{}:{session:target()}
  let reading=false
  async function refresh(){
    if(reading||!profile()||!p.view.websocket)return
    reading=true
    try{setState(await p.api.post<State>("services",{action:"socket_status"}))}finally{reading=false}
  }
  async function send(op:string,opts:Dict){
    const result=await p.api.post<{id?:string;recipients?:number}>("services",{action:"socket_control",expected:p.view.revision,request:{op,...opts}})
    await refresh()
    p.notice(result.id?result.id+" queued for "+result.recipients+" session(s).":"Socket command accepted.")
  }
  onMount(()=>void p.work(refresh))
  every(800,()=>void refresh().catch(()=>{}))
  return <Show when={p.view.websocket} fallback={<p>Use a build with the realtime feature to run WebSocket services.</p>}>
    <Show when={profile()} fallback={<Panel title="No active WebSocket service"><p>Review and activate a service with a socket profile. Your clients can then connect from the same computer.</p>
      <button onClick={p.start}>Load WebSocket draft</button></Panel>}>{s=><>
      <Panel title="WebSocket controls" tools={<button onClick={()=>void p.work(refresh)}>Refresh sockets</button>}>
        <div class="cluster">
          <span class="badge">{sessions().filter(v=>v.connected).length} connected</span>
          <code class="break">{endpoint(p.base,s())}</code>
          <span class="tag">{String(s().config?.protocol)}</span>
        </div>
        <div class="svc-fields">
          <label>Socket service<select value={selected()} onChange={e=>{set(e.currentTarget.value);to("all")}}>
            <For each={services()}>{item=><option>{item.id}</option>}</For></select></label>
          <label>Recipient<select value={target()} onChange={e=>to(e.currentTarget.value)}>
            <option value="all">All sessions</option>
            <For each={s().config?.rooms as string[]}>{room=><option value={"room:"+room}>Room · {room}</option>}</For>
            <Index each={sessions()}>{peer=><option value={peer().session}>{peer().session.slice(0,13)}</option>}</Index>
          </select></label>
          <label>Delay (ms)<input type="number" min="0" max="60000" value={delay()} onChange={e=>ms(e.currentTarget.valueAsNumber)}/></label>
        </div>
        <div class="db-edit"><label>Event name<input value={event()} onInput={e=>name(e.currentTarget.value)}/></label>
          <label>Message data<input value={message()} onInput={e=>text(e.currentTarget.value)}/></label></div>
        <div class="cluster">
          <label class="svc-check"><input type="checkbox" checked={hold()} onChange={e=>pause(e.currentTarget.checked)}/>Hold</label>
          <label class="svc-check"><input type="checkbox" checked={dup()} onChange={e=>twice(e.currentTarget.checked)}/>Duplicate</label>
          <label class="svc-check"><input type="checkbox" checked={drop()} onChange={e=>lose(e.currentTarget.checked)}/>Drop</label>
          <span class="stretch"/>
          <button class="primary" disabled={!sessions().length} onClick={()=>void p.work(()=>send("send",{service:selected(),...scope(),event:event(),data:parse(message()),delivery:{delay_ms:delay(),hold:hold(),duplicate:dup(),drop:drop()}}))}>Send event</button>
        </div>
      </Panel>
      <div class="two">
        <Panel title="Sessions" tools={<button onClick={()=>void p.work(()=>send("drain",{service:selected()}))}>Close all</button>}>
          <Index each={sessions()} fallback={<div class="svc-empty">Waiting for clients</div>}>{peer=>
            <div class="stack svc-grant">
              <div class="cluster"><b>{peer().session.slice(0,13)}</b><span class="tag">{peer().connected?"Connected":"Resumable"}</span>
                <small>{peer().ack} / {peer().sequence} acknowledged</small>
                <button class="bare" onClick={()=>void p.work(()=>send("close",{session:peer().session,code:1000}))}>Close socket</button></div>
              <Index each={peer().rooms}>{room=><button onClick={()=>void p.work(()=>send("revoke",{session:peer().session,room:room()}))}>Revoke {room()}</button>}</Index>
              <Index each={peer().queued}>{entry=><div class="cluster">
                <code>{entry().event}</code><small>{entry().bytes} bytes · {entry().held?"Held":"Waiting"}</small>
                <Show when={entry().held}><button onClick={()=>void p.work(()=>send("release",{session:peer().session,id:entry().id,data:parse(message())}))}>Replace and send</button></Show>
                <button onClick={()=>void p.work(()=>send("cancel",{session:peer().session,id:entry().id}))}>Discard</button>
              </div>}</Index>
            </div>
          }</Index>
        </Panel>
        <Panel title="Message timeline"><Index each={state()?.timeline.slice(-24).toReversed()} fallback={<p>Only connection and delivery metadata appears here.</p>}>{e=>
          <div class="cluster line"><code>{e().at_ms} ms</code><span class="tag">{e().direction}</span>
            <b>{e().event}</b><small>{e().id??e().session.slice(0,12)} · {e().bytes} bytes</small></div>
        }</Index></Panel>
      </div>
    </>}</Show>
  </Show>
}
