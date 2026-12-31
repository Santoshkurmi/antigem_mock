import {For,Show,createSignal,onMount,onCleanup} from "solid-js"
import {type Api,every,errorText,label} from "./api"
import {Panel} from "./sections"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {blank,RequestFields,resolveDraft,type Draft} from "./client-request"
import {Response,type Transfer} from "./client-result"
import type {Dict} from "./service-types"

type Profile={id:string;kind:string;address:string;origin:string;methods:string[];paths:string[];per_second:number;calls:number;
  credential:boolean;cookie:boolean;capture_allowed:boolean;effect:string;data:string;ttl_seconds:number;can_request:boolean;tls?:string}
type Ticket={id:number;actor:string;profile:string;used:number;seconds:number;state:string;capture_for?:number}
type Receipt=Transfer&{effect:string;uncertain:boolean;grant:number;sequence:number;remaining:number;capture:boolean;profile:string;path:string;sent:boolean}
type View={actor:string;owner:boolean;profiles:Profile[];tickets:Ticket[];receipts:Receipt[];running:number[]}
type Review={grant:number;remaining:number;preview:Dict;profile:Profile;effect:string;capture:boolean;review:string}
export default function Targets(p:{api:Api}){
  const [state,refresh]=createSignal<View>()
  const [selected,choose]=createSignal("")
  const [draft,edit]=createSignal<Draft>(blank())
  const [review,seal]=createSignal<Review>()
  const [capture,keep]=createSignal(false)
  const [current,show]=createSignal<Receipt>()
  const [busy,lock]=createSignal(false)
  const [issue,say]=createSignal("")
  const profile=()=>state()?.profiles.find(v=>v.id===selected())
  const tickets=()=>state()?.tickets.filter(t=>t.profile===selected()&&["pending","approved"].includes(t.state))??[]
  const own=()=>tickets().filter(t=>t.actor===state()?.actor)
  const grant=()=>own().find(t=>!t.capture_for&&t.state==="approved")
  const retention=()=>own().find(t=>t.capture_for===grant()?.id&&t.capture_for&&t.state==="approved")
  const pending=()=>current()?.state==="pending"
  let polling=false,closed=false
  const call=<T,>(name:string,values:Dict={})=>p.api.post<T>("service-client",{action:"client_target_"+name,...values})
  function set(change:Partial<Draft>){
    edit({...draft(),...change});seal(undefined);say("")
  }
  function select(id:string){
    choose(id)
    const v=profile()
    if(v)set({...blank(),method:v.methods[0]!,url:v.paths[0]!,query:[],path:[]})
    keep(false);show(undefined)
  }
  async function load(){
    const next=await call<View>("status")
    if(closed)return
    refresh(next)
    if(!selected()&&next.profiles.length)select(next.profiles[0]!.id)
    if(review()?.grant!==grant()?.id)seal(undefined)
    if(!retention()&&capture()){keep(false);seal(undefined)}
    if(!pending()&&current()?.base64&&(!grant()||current()?.capture&&!retention()))show(undefined)
  }
  async function run(fn:()=>Promise<void>){
    if(busy())return
    lock(true);say("")
    try{await fn()}catch(e){say(e instanceof SyntaxError?"Check the JSON body.":errorText(e));seal(undefined)}
    finally{lock(false)}
  }
  async function poll(){
    if(polling||busy()||closed)return
    polling=true
    try{
      const id=current()?.id
      if(id&&pending()){
        const result=await call<Receipt>("result",{id})
        if(id===current()?.id&&!closed)show(result)
      }
      await load()
    }catch(e){say(errorText(e))}finally{polling=false}
  }
  function change(name:string,data:Dict){
    void run(async()=>{
      await call(name,data);seal(undefined)
      if(name==="halt"&&!pending())show(undefined)
      if((name==="stop"||name==="halt")&&pending())show(await call<Receipt>("result",{id:current()?.id}))
      await load()
    })
  }
  function args(){
    return {grant:grant()?.id,capture:capture(),...resolveDraft(draft(),false)}
  }
  function inspect(){
    void run(async()=>{show(undefined);seal(await call<Review>("preview",args()))})
  }
  function send(){
    void run(async()=>{
      const reviewed=review()?.review
      seal(undefined)
      show(await call<Receipt>("send",{...args(),reviewed}))
      await load()
    })
  }
  onMount(()=>void run(load))
  onCleanup(()=>{closed=true;if(pending())void call("stop",{id:current()?.id}).catch(()=>{})})
  every(600,()=>void poll())
  return <div class="stack">
    <div class="svc-strip">
      <div><b>Approved targets</b><small>Client sends are separate from simulated incoming requests.</small></div>
      <div class="cluster"><button onClick={()=>change("stop",{})} disabled={busy()}><Icon name="stop"/>Stop my sends</button>
        <button class="destructive" onClick={()=>change("halt",{})} disabled={busy()}><Icon name="lock"/>Revoke all grants</button></div>
    </div>
    <Show when={issue()}><p class="warning" role="alert">{issue()}</p></Show>
    <div class="two">
      <Panel title="Host profiles" tools={<button class="bare" onClick={()=>void run(load)}><Icon name="reload"/>Refresh grants</button>}>
        <For each={state()?.profiles}>{v=><button class="svc-item" disabled={pending()} aria-pressed={selected()===v.id} onClick={()=>select(v.id)}>
          <span class="svc-method" data-verb={v.effect==="write"?"DELETE":"GET"}>{v.effect.toUpperCase()}</span>
          <span class="stretch"><b>{v.id}</b><small>{v.origin}</small></span><Icon name="right"/>
        </button>}</For>
        <Show when={profile()}>{v=><>
          <dl>
            <dt>Address</dt><dd><code>{v().address}</code></dd>
            <dt>Methods</dt><dd>{v().methods.join(", ")}</dd>
            <dt>Exact paths</dt><dd><code>{v().paths.join(" · ")}</code></dd>
            <dt>Scope</dt><dd>{v().data} · {v().kind} · {v().tls?"Private CA":"HTTP loopback"}</dd>
            <dt>Limits</dt><dd>{v().calls} sends · {v().per_second}/s · {v().ttl_seconds} s</dd>
            <dt>Credentials</dt><dd>{v().credential?"Host bearer":"No bearer"} · {v().cookie?"Host cookie":"No cookie"}</dd>
          </dl>
          <div class="cluster">
            <Show when={v().can_request&&!own().some(t=>!t.capture_for)}>
              <button disabled={busy()} onClick={()=>change("request",{profile:selected()})}>Request access</button>
            </Show>
            <Show when={grant()&&v().capture_allowed&&!own().some(t=>!!t.capture_for)}>
              <button disabled={busy()} onClick={()=>change("request",{profile:selected(),capture_for:grant()?.id})}>Request capture</button>
            </Show>
          </div>
        </>}</Show>
        <For each={tickets()}>{t=><div class="stack svc-base">
          <div class="pair"><b>#{t.id} · {t.actor} · {t.capture_for?"capture for #"+t.capture_for:"access"}</b><span class="tag">{t.state} · {t.seconds} s</span></div>
          <div class="cluster">
            <Show when={t.state==="pending"} fallback={<>
              <small>{t.used} calls used</small>
              <button class="destructive" disabled={busy()} onClick={()=>change("revoke",{id:t.id})}>Revoke #{t.id}</button>
            </>}>
              <button class="primary" disabled={busy()} onClick={()=>change("decide",{id:t.id,allow:true})}>Approve {t.capture_for?"capture":"access"} #{t.id}</button>
              <button disabled={busy()} onClick={()=>change("decide",{id:t.id,allow:false})}>Deny #{t.id}</button>
            </Show>
          </div>
        </div>}</For>
      </Panel>
      <Panel title="Review and send" tools={<span class="tag">No redirects or retries</span>}>
        <Show when={profile()}>{v=><>
          <code class="svc-command">{v().origin}</code>
          <div class="cluster">
            <select aria-label="Target method" class="narrow" value={draft().method} onChange={e=>set({method:e.currentTarget.value})}>
              <For each={v().methods}>{m=><option>{m}</option>}</For></select>
            <select aria-label="Target path" class="stretch" value={draft().url} onChange={e=>set({url:e.currentTarget.value})}>
              <For each={v().paths}>{path=><option>{path}</option>}</For></select>
          </div>
          <RequestFields target socket={false} draft={draft()} set={set} issue={say}/>
          <p class={v().effect==="write"?"warning":"banner"}>{v().effect==="write"?"This request can change the target’s data.":"Read requests only."} Cancel closes the connection. Verify uncertain writes separately.</p>
          <Show when={retention()} fallback={<small>Responses are available once. Retaining a body requires a separate capture grant.</small>}>
            <label class="svc-check"><input type="checkbox" checked={capture()} onChange={e=>{keep(e.currentTarget.checked);seal(undefined)}}/>Keep this response until capture expires</label></Show>
          <div class="cluster">
            <button disabled={!grant()||pending()||busy()} onClick={inspect}><Icon name="eye"/>Preview target request</button>
            <Show when={pending()}><button class="destructive" onClick={()=>change("stop",{id:current()?.id})}>Stop transfer</button></Show>
          </div>
          <Show when={review()}>{r=><>
            <b>Grant #{r().grant} · {r().remaining} calls remaining</b>
            <pre aria-label="Effective request">{pretty(r().preview)}</pre>
            <button class="primary" disabled={busy()||pending()} onClick={send}>Send reviewed request <Icon name="arrow"/></button>
          </>}</Show>
          <Show when={pending()}><progress/><small>{current()?.progress?.bytes??0} bytes received</small></Show>
          <Show when={current()&&!pending()}><Response row={current()!}/></Show>
        </>}</Show>
      </Panel>
    </div>
    <Panel title="Send receipts">
      <For each={state()?.receipts} fallback={<p>Transfer metadata stays in this session. A simulator miss never sends to a target.</p>}>{r=>
        <div class="client-record">
          <div class="cluster"><b>#{r.id} · {r.profile}</b><code>{r.method} {r.path}</code><small>Grant #{r.grant} · Send {r.sequence} · {r.remaining} left</small></div>
          <span class="badge" classList={{"svc-bad":r.state!=="complete"}}>{r.status} {label(r.state)} {r.uncertain?"· Unknown outcome":""}</span>
          <Show when={r.capture&&r.grant===grant()?.id&&retention()&&!pending()}><button onClick={()=>void run(async()=>{show(await call<Receipt>("result",{id:r.id}))})}>View #{r.id}</button></Show>
        </div>}</For>
    </Panel>
  </div>
}
