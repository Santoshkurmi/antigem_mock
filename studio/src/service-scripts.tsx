import {For,Show,createSignal,onCleanup,onMount} from "solid-js"
import {type Api,download,errorText,label} from "./api"
import {Panel} from "./sections"
import {Icon} from "./icons"
import {pretty} from "./doc"
import type {Dict,Task,View} from "./service-types"

type Script={schema:string;id:string;hook:string;service:string;target:string;source:string;access:string[];seed:number;variables:string[];events:string[];reads:Dict[]}
type Review={id:string;script:Script;digest:string}
type Grant={id:string;live:boolean;digest:string;target:string;hook:string;service:string}
type Status={enabled:boolean;available:boolean;approved:Grant[];pending:Review[];runtime:string;revision:number;api:string}
type Result={job:number;state:string;passed?:boolean;error?:string;output?:Dict}
type Props={api:Api;view:View;work:Task;say:(v:string)=>void;issue:(v:string)=>void;busy:boolean}
const example:Script={schema:"antigem.javascript/v1",id:"loyalty",service:"shop",target:"charge.discount",hook:"workflow",
  source:"const price = api.db.get('products', 'p1').price\napi.assert('catalog', price === 500)\nconst total = Math.round(api.value * 0.75)\napi.checkpoint('discount', {total, time: api.now(), draw: api.random()})\nreturn total",
  access:["value","assert","debug","clock","random"],variables:[],events:[],reads:[{table:"products",id:"p1",fields:["price"]}],seed:42}
const context={value:1120,now_ms:25,rows:[{table:"products",id:"p1",data:{price:500}}]}
const hooks=["validation","mapping","response","workflow","socket","pre_request","post_response"]
const access=["value","request","response","event","assert","debug","clock","random"]

export default function Scripts(p:Props){
  const [status,show]=createSignal<Status>()
  const [draft,set]=createSignal(example)
  const [reads,project]=createSignal(pretty(example.reads))
  const [vars,variables]=createSignal("")
  const [events,emit]=createSignal("")
  const [fixture,input]=createSignal(pretty(context))
  const [point,stop]=createSignal("")
  const [delay,wait]=createSignal(0)
  const [review,inspect]=createSignal<Review>()
  const [target,select]=createSignal<Grant>()
  const [job,display]=createSignal<Result>()
  const [disable,confirm]=createSignal(false)
  const [attach,warn]=createSignal(false)
  const call=<T,>(op:string,params:Dict={})=>p.api.post<T>("service-scripts",{action:"script_"+op,...params})
  const expected=()=>p.view.revision
  const stale=()=>status()?.revision!==expected()
  const list=(s:string)=>s.split(",").map(v=>v.trim()).filter(Boolean)
  let serial=0,disposed=false
  onCleanup(()=>{disposed=true;serial++})
  async function load(){
    const v=await call<Status>("status")
    show(v)
    if(!v.approved.some(g=>g.digest===target()?.digest))select(undefined)
    if(!v.pending.some(g=>g.digest===review()?.digest))inspect(undefined)
  }
  onMount(()=>{void load().catch(e=>p.issue(errorText(e)))})
  function reset(){
    inspect(undefined);warn(false);p.say("");p.issue("")
  }
  function patch(change:Partial<Script>){reset();set({...draft(),...change})}
  function open(value:Script){
    if(value?.schema!==example.schema||typeof value.source!=="string"||typeof value.id!=="string"||
      typeof value.service!=="string"||typeof value.target!=="string"||!hooks.includes(value.hook)||
      ![value.events??[],value.access??[],value.variables??[]].every(v=>Array.isArray(v)&&v.every(k=>typeof k==="string"))){
      p.issue("Choose a JavaScript v1 declaration exported from API Studio.")
      return false
    }
    reset()
    set({...value,seed:value.seed??0,access:value.access??[],reads:value.reads??[],events:value.events??[],variables:value.variables??[]})
    project(pretty(value.reads??[]));variables((value.variables??[]).join(", "));emit((value.events??[]).join(", "))
    return true
  }
  async function read(file?:File){
    if(!file)return
    if(file.size>32768){p.issue("Choose a script declaration up to 32 KiB.");return}
    const source=JSON.parse(await file.text())
    if(open(source?.script??source))p.say("Imported as text. Review permissions before running a fixture.")
  }
  async function lint(){
    reset()
    const script={...draft(),variables:list(vars()),events:list(events()),reads:JSON.parse(reads())}
    const result=await call<Review>("review",{script,expected:expected()})
    inspect(result);await load()
    p.say("Syntax checked. Review the exact source and permissions below.")
  }
  async function decide(mode:string){
    const v=review()!
    const state=await call<Status>("decide",{mode,id:v.id,reviewed:v.digest,expected:expected()})
    show(state);reset()
    if(mode!=="deny")choose(state.approved.find(g=>g.digest===v.digest)!)
    p.say(mode==="deny"?"Draft rejected.":mode==="live"?"Attached for this service session.":"Approved for isolated fixtures.")
  }
  function choose(g:Grant){
    select(g);display(undefined);serial++
  }
  async function execute(){
    const g=target()!
    const n=++serial
    const started=await call<Result>("test",{id:g.id,reviewed:g.digest,expected:expected(),context:JSON.parse(fixture()),
      breakpoint:point()||undefined,delay_ms:delay()})
    display(started)
    const poll=async()=>{
      if(disposed||serial!==n)return
      try{
        const done=await call<Result>("result",{job:started.job})
        if(disposed||serial!==n)return
        display(done)
        if(done.state==="pending")setTimeout(()=>void poll(),120)
      }catch(e){if(serial===n)p.issue(errorText(e))}
    }
    void poll()
  }
  const pending=()=>job()?.state==="pending"
  const scopes=(hook:string)=>hook==="workflow"?"Function.node":hook==="socket"?"Incoming event":hook.endsWith("_request")||hook==="post_response"?"Collection.step":"Route ID"
  return <Show when={status()}>{state=><div class="stack">
    <div class="svc-strip">
      <div><b>JavaScript hooks</b><small>{state().available?state().runtime:"Engine unavailable for this build"} · {state().api}</small></div>
      <div class="cluster">
        <span class="tag">{state().enabled?state().approved.length+" approved":"Disabled"}</span>
        <button onClick={()=>void p.work(load)}><Icon name="reload"/>Check reviews</button>
        <Show when={state().enabled}><button class="destructive" onClick={()=>confirm(true)}>Disable engine</button></Show>
      </div>
    </div>
    <Show when={disable()}><div class="cluster warning">Remove all script grants and stop pending fixtures until restart?
      <button onClick={()=>void p.work(async()=>{show(await call<Status>("disable"));serial++;confirm(false);reset()})}>Confirm disable</button>
      <button onClick={()=>confirm(false)}>Go back</button></div></Show>
    <Show when={state().enabled&&p.view.active&&!stale()} fallback={<Panel title="Scripts are inactive">
      <p>{stale()?"Refresh the project to use its current revision.":state().enabled?"Activate a project first. Try Shop with flows to test a discount.":"Launch a supported build with --services --scripts to review JavaScript. Sign in with the local owner file."}</p>
      <p>Declarative workflows remain available. Source files have no authority when imported.</p>
    </Panel>}>
      <Show when={state().pending.length}><div class="cluster"><b>Pending review</b><For each={state().pending}>{v=>
        <button aria-pressed={review()?.digest===v.digest} onClick={()=>{if(open(v.script))inspect(v)}}>{v.id} · {v.digest.slice(0,8)}</button>}</For></div></Show>
      <div class="two">
        <div class="stack">
          <Panel title="Hook editor" tools={<button onClick={()=>{open(example);input(pretty(context))}}>Discount example</button>}>
            <div class="two"><label>Script ID<input value={draft().id} onInput={e=>patch({id:e.currentTarget.value})}/></label>
              <label>Service ID<input value={draft().service} onInput={e=>patch({service:e.currentTarget.value})}/></label></div>
            <div class="two"><label>Run at<select value={draft().hook} onChange={e=>patch({hook:e.currentTarget.value})}>
              <For each={hooks}>{v=><option value={v}>{label(v)}</option>}</For></select></label>
              <label>{scopes(draft().hook)}<input value={draft().target} onInput={e=>patch({target:e.currentTarget.value})}/></label></div>
            <label>JavaScript source<textarea class="code-input" rows="11" spellcheck={false} value={draft().source} onInput={e=>patch({source:e.currentTarget.value})}/></label>
            <small>Return a JSON value. Use api.checkpoint(name, value) to inspect a fixture.</small>
            <b>Permissions</b>
            <div class="svc-grants"><For each={access}>{key=><label class="svc-check">
              <input type="checkbox" checked={draft().access.includes(key)} onChange={e=>patch({access:e.currentTarget.checked?[...draft().access,key]:draft().access.filter(k=>k!==key)})}/>{label(key)}</label>}</For></div>
            <details><summary>Database fields, events, variables and seed</summary><div class="stack">
              <label>Database projections<textarea class="code-input" rows="5" value={reads()} onInput={e=>{reset();project(e.currentTarget.value)}}/></label>
              <label>Workflow events<input placeholder="Comma-separated names" value={events()} onInput={e=>{reset();emit(e.currentTarget.value)}}/></label>
              <label>Collection variables<input placeholder="Comma-separated names" value={vars()} onInput={e=>{reset();variables(e.currentTarget.value)}}/></label>
              <label>Random seed<input type="number" min="0" value={draft().seed} onInput={e=>patch({seed:e.currentTarget.valueAsNumber})}/></label>
            </div></details>
            <button class="primary" disabled={p.busy} onClick={()=>void p.work(lint)}>Lint and review</button>
            <label>Import inactive script<input type="file" accept=".json" onChange={e=>{const f=e.currentTarget.files?.[0];e.currentTarget.value="";void p.work(()=>read(f))}}/></label>
          </Panel>
        </div>
        <div class="stack">
          <Show when={review()}>{v=><Panel title="Review script" tools={<span class="tag">Inactive draft</span>}>
            <b>{v().script.service} · {label(v().script.hook)} · {v().script.target}</b>
            <pre>{v().script.source}</pre>
            <pre>{pretty({...v().script,source:undefined})}</pre>
            <code>{v().digest}</code>
            <small>Applies only to revision {expected()}. A live grant changes matching requests for every actor using this target.</small>
            <Show when={attach()} fallback={<div class="cluster">
              <button class="primary" onClick={()=>void p.work(()=>decide("fixture"))}>Approve fixture only</button>
              <button onClick={()=>warn(true)}>Attach to service</button>
              <button onClick={()=>void p.work(()=>decide("deny"))}>Reject draft</button></div>}>
              <div class="cluster warning"><button onClick={()=>void p.work(()=>decide("live"))}>Confirm attachment</button>
                <button onClick={()=>warn(false)}>Go back</button></div>
            </Show>
          </Panel>}</Show>
          <Panel title="Session grants">
            <For each={state().approved} fallback={<div class="svc-empty"><b>No approved scripts</b>
              <small>Review a script to test it here. An assistant can propose source for you to inspect.</small></div>}>{v=>
              <div class="stack">
                <button class="svc-item" aria-pressed={v.digest===target()?.digest} onClick={()=>choose(v)}>
                  <span><b>{v.id} · {v.live?"Live":"Fixture"}</b><small>{v.service} / {v.target} · {v.digest.slice(0,10)}</small></span></button>
                <div class="cluster"><button onClick={()=>void p.work(async()=>{const packet=await call<{script:Script}>("export",{id:v.id});open(packet.script)})}>Edit {v.id}</button>
                <button onClick={()=>void p.work(async()=>download(v.id+".json",await call("export",{id:v.id})))}>Export {v.id}</button>
                <button class="destructive" onClick={()=>void p.work(async()=>{await call("revoke",{id:v.id,expected:expected()});await load()})}>Revoke {v.id}</button></div>
              </div>}</For>
          </Panel>
          <Show when={target()}>{g=><Panel title={"Test "+g().id} tools={<span class="tag">Fixture only</span>}>
            <small>Runs approved digest {g().digest.slice(0,12)} with synthetic data. Editor changes require another review.</small>
            <label>Fixture input<textarea class="code-input" rows="7" value={fixture()} onInput={e=>input(e.currentTarget.value)}/></label>
            <div class="two"><label>Breakpoint<input placeholder="discount" value={point()} onInput={e=>stop(e.currentTarget.value)}/></label>
              <label>Delay (ms)<input type="number" min="0" max="5000" value={delay()} onInput={e=>wait(e.currentTarget.valueAsNumber)}/></label></div>
            <div class="cluster">
              <button class="primary" disabled={p.busy||pending()} onClick={()=>void p.work(execute)}>Run fixture</button>
              <Show when={pending()}><button onClick={()=>void p.work(async()=>{serial++;display(await call<Result>("cancel",{job:job()?.job}))})}>Cancel fixture</button></Show>
            </div>
            <Show when={job()}>{v=><div class="stack" role="status"><b>{v().state==="done"?v().passed?"Assertions passed":"Assertion failed":label(v().state)}</b>
              <Show when={typeof v().output?.value==="number"}><div class="svc-strip"><small>Return value</small><b>{String(v().output?.value)}</b></div></Show>
              <Show when={v().error}><p class="warning">{label(v().error!)}</p></Show>
              <Show when={v().output}><pre>{pretty(v().output)}</pre></Show>
            </div>}</Show>
          </Panel>}</Show>
          <Panel title="Runtime limits">
            <div class="svc-flow"><span>8 MiB heap</span><span>120 ms</span><span>16 KiB output</span></div>
            <small>Each invocation starts a fresh worker. No host files, network, environment, timers or external packages. Restarting clears approvals.</small>
          </Panel>
        </div>
      </div>
    </Show>
  </div>}</Show>
}
