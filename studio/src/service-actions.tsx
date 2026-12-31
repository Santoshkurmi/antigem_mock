import {For,Show,createSignal,onMount,onCleanup} from "solid-js"
import {type Api,label,errorText} from "./api"
import {Panel} from "./sections"
import {Icon} from "./icons"
import {pretty} from "./doc"
import type {Dict,Task,View} from "./service-types"
type Profile={name:string;service:string;tenant:string;adapter:string;post_path?:string;available:boolean;profile:string;effect:string;timeout_ms:number;fixture:boolean;record:boolean;fields:string[]}
type Row={receipt:string;name:string;state:string;id:string;status:number;error?:string;result?:Dict;scope:{actor:string;run:string}}
type Proposal={approved:boolean;via:string;review:string;receipt:string;remaining_ms:number;details:Dict}
type Status={disabled:boolean;revision:number;profiles:Profile[];approvals:Proposal[];receipts:Row[]}
type Props={api:Api;view:View;work:Task;say:(v:string)=>void;issue:(v:string)=>void;busy:boolean}
const sample=(v:View)=>({id:"thumbnail",tenant:"default",project:v.active?.id,service:v.active?.services[0]?.id,
  adapter:{kind:"fixture"},input:{type:"object",required:["image"],properties:{image:{type:"string",minLength:1}}},
  fields:["height","width"],output:{type:"object",required:["width","height"],properties:{height:{type:"integer"},width:{type:"integer"}}},
  fixture:{width:240,height:160},timeout_ms:5000})
export default function Actions(p:Props){
  const [status,show]=createSignal<Status>()
  const [draft,write]=createSignal(pretty(sample(p.view)))
  const [name,choose]=createSignal("")
  const [id,identify]=createSignal("preview1")
  const [run,selectRun]=createSignal("main")
  const [actor,as]=createSignal("default")
  const [key,pick]=createSignal(1)
  const [mode,select]=createSignal("fixture")
  const [branch,route]=createSignal("fixture")
  const [via,lane]=createSignal("operator")
  const [input,edit]=createSignal(pretty({image:"sample.png"}))
  const [source,record]=createSignal("")
  const [answer,enter]=createSignal(pretty({width:240,height:160}))
  const [result,read]=createSignal<Row>()
  const [proposal,review]=createSignal<Proposal>()
  const [off,confirm]=createSignal(false)
  const [outcome,observe]=createSignal("confirmed")
  const profile=()=>status()?.profiles.find(v=>v.name===name())
  const target=()=>mode()==="hybrid"?branch():mode()
  const live=()=>["live","record"].includes(target())
  const expected=()=>p.view.revision
  const call=<T,>(op:string,fields:Dict={})=>p.api.post<T>("service-actions",{action:"action_"+op,...fields})
  const issue=(op:string,extra:Dict={})=>call<Status>(op,{expected:expected(),...extra})
  let disposed=false,serial=0
  onCleanup(()=>{disposed=true;serial++})
  async function refresh(){
    const current=await call<Status>("status")
    show(current)
    if(!profile())choose(current.profiles[0]?.name??"")
    review(current.approvals.find(v=>v.review===proposal()?.review))
  }
  onMount(()=>void refresh().catch(e=>p.issue(errorText(e))))
  async function define(){
    const profile=JSON.parse(draft())
    show(await issue("define",{profile}));choose(profile.id)
    select(profile.adapter.kind)
    p.say("Temporary action registered. It expires on project change or restart.")
  }
  function prepare(){
    const config=profile()!
    const scope={service:config.service,tenant:config.tenant,run:run(),actor:via()==="collection"?"collection":actor(),key_id:key()}
    const request={name:name(),id:id(),input:JSON.parse(input()),mode:mode(),branch:mode()==="hybrid"?branch():undefined,
      source:target()==="replay"?source():undefined}
    return {expected:expected(),scope,request}
  }
  async function propose(){
    const plan=await call<{receipt:string}>("review",{...prepare(),via:via()})
    await refresh()
    review(status()?.approvals.find(v=>v.receipt===plan.receipt))
    p.say("Inspect the exact request, adapter and output policy before granting access.")
  }
  async function decide(v:Proposal,approve:boolean){
    show(await issue("decide",{receipt:v.receipt,reviewed:v.review,approve}))
    review(undefined)
    p.say(approve?"One use approved. Only the reviewed call can consume it.":"Request declined.")
  }
  async function inspect(receipt:string){
    const ticket=++serial
    const check=async()=>{
      if(disposed||serial!==ticket)return
      const row=await call<Row>("result",{receipt})
      if(ticket!==serial||disposed)return
      read(row)
      if(row.state==="pending")setTimeout(()=>void check().catch(e=>p.issue(errorText(e))),150)
      else await refresh()
    }
    await check()
  }
  function operate(op:string,fields:Dict={}){
    void p.work(async()=>{
      const row=await call<Row>(op,{expected:expected(),receipt:result()!.receipt,...fields})
      await inspect(row.receipt)
    })
  }
  async function invoke(){
    const started=await call<Row>("invoke",prepare())
    await inspect(started.receipt)
  }
  const options=["fixture","manual","live","record","replay","hybrid"]
  return <Show when={p.view.active} fallback={<Panel title="External actions"><p>Activate a project to define an image fixture or review a named host action.</p></Panel>}>
    <Show when={status()}>{data=><div class="stack">
      <div class="svc-strip">
        <div><b>External actions</b><small>{data().profiles.length} profiles · {data().disabled?"Live access disabled":"Live calls require individual approval"}</small></div>
        <div class="cluster"><button onClick={()=>void p.work(refresh)}><Icon name="reload"/>Refresh actions</button>
        <Show when={!data().disabled}><button class="destructive" onClick={()=>confirm(true)}>Stop live calls</button></Show></div>
      </div>
      <Show when={off()}><div class="cluster warning">Revoke grants and interrupt pending calls until restart?
        <button onClick={()=>void p.work(async()=>{show(await call<Status>("disable"));confirm(false);review(undefined);read(undefined)})}>Confirm stop</button>
        <button onClick={()=>confirm(false)}>Go back</button></div></Show>
      <Show when={data().revision!==expected()}><p class="warning">The live revision changed. Refresh the project first.</p></Show>
      <div class="two">
        <div class="stack">
          <Panel title="Call an action" tools={<span class="tag">Revision {expected()}</span>}>
            <Show when={profile()} fallback={<p>Start with a temporary fixture below, or load a reviewed private file with --service-actions.</p>}>{config=><>
              <label>Action profile<select value={name()} onChange={e=>choose(e.currentTarget.value)}><For each={data().profiles}>{v=>
                <option value={v.name}>{v.name} · {v.adapter}</option>}</For></select></label>
              <div class="svc-flow"><span>{config().service}</span><span>{config().tenant}</span><span>{config().effect}</span><span>{config().timeout_ms} ms</span></div>
              <code>POST /services/v1/{config().service}/_actions/{config().name}</code>
              <Show when={config().post_path}><small>Direct JSON POST /services/v1/{config().service}/{config().post_path} with Idempotency-Key</small></Show>
              <div class="two"><label>Invocation ID<input value={id()} onInput={e=>identify(e.currentTarget.value)}/></label>
              <label>Action mode<select value={mode()} onChange={e=>select(e.currentTarget.value)}><For each={options}>{v=><option>{v}</option>}</For></select></label></div>
              <Show when={mode()==="hybrid"}><label>Explicit branch<select value={branch()} onChange={e=>route(e.currentTarget.value)}>
                <For each={options.slice(0,-1)}>{v=><option>{v}</option>}</For></select></label></Show>
              <Show when={live()}><label>Approved caller<select value={via()} onChange={e=>lane(e.currentTarget.value)}>
                <option value="operator">This operator</option><option value="service">Service endpoint</option><option value="collection">Next matching collection</option>
              </select></label></Show>
              <div class="two"><label>{via()==="collection"?"Collection ID":"Action run"}<input value={run()} onInput={e=>selectRun(e.currentTarget.value)}/></label>
                <label>Key ID<input type="number" min="1" value={key()} onInput={e=>pick(e.currentTarget.valueAsNumber)}/></label></div>
              <label>Actor<input value={via()==="collection"?"collection":actor()} disabled={via()==="collection"} onInput={e=>as(e.currentTarget.value)}/></label>
              <Show when={target()==="replay"}><label>Source receipt<input value={source()} onInput={e=>record(e.currentTarget.value)}/></label></Show>
              <label>Action input<textarea class="code-input" rows="5" value={input()} onInput={e=>edit(e.currentTarget.value)}/></label>
              <Show when={live()&&(!config().available||data().disabled)}><p class="warning">Live execution is unavailable for this adapter.</p></Show>
              <div class="cluster"><Show when={live()}><button disabled={data().disabled||!config().available||p.busy} onClick={()=>void p.work(propose)}>Request approval</button></Show>
              <Show when={!live()||via()==="operator"}><button disabled={p.busy||live()&&(!config().available||data().disabled)}
                class="primary" onClick={()=>void p.work(invoke)}>{live()?"Use approved call":"Run action"}</button></Show></div>
            </>}</Show>
          </Panel>
          <Panel title="Temporary fixture">
            <small>Choose fixture or manual in the adapter. Executable and file access require a separate host profile.</small>
            <label>Action definition<textarea class="code-input" rows="8" value={draft()} onInput={e=>write(e.currentTarget.value)}/></label>
            <button disabled={p.busy} onClick={()=>void p.work(define)}>Register action</button>
          </Panel>
        </div>
        <div class="stack">
          <Show when={data().approvals.length}><Panel title="Host review">
            <For each={data().approvals}>{v=><div class="cluster">
              <button aria-pressed={v.review===proposal()?.review} onClick={()=>review(v)}>{v.approved?"Approved":"Review"} · {v.via} · {v.review.slice(0,8)}</button>
              <button onClick={()=>void p.work(async()=>{show(await issue("revoke",{receipt:v.receipt}));review(undefined)})}>Revoke {v.review.slice(0,8)}</button>
            </div>}</For>
            <Show when={proposal()}>{v=><>
              <code>{v().review}</code><small>{v().remaining_ms} ms remaining at last refresh</small><pre>{pretty(v().details)}</pre>
              <Show when={!v().approved}><div class="cluster"><button class="primary" onClick={()=>void p.work(()=>decide(v(),true))}>Approve once</button>
                <button onClick={()=>void p.work(()=>decide(v(),false))}>Reject call</button></div></Show>
            </>}</Show>
          </Panel></Show>
          <Show when={result()}>{row=><Panel title={"Result · "+row().id} tools={<span class="tag">{label(row().state)}</span>}>
            <code>{row().receipt}</code>
            <Show when={row().error}><p class="warning">{label(row().error!)}</p></Show>
            <Show when={row().result}><pre>{pretty(row().result)}</pre></Show>
            <Show when={row().state==="waiting"}><label>Manual response<textarea class="code-input" rows="4" value={answer()} onInput={e=>enter(e.currentTarget.value)}/></label>
              <button onClick={()=>{try{operate("answer",{value:JSON.parse(answer())})}catch{p.issue("Check the response JSON.")}}}>Submit response</button></Show>
            <Show when={["pending","waiting"].includes(row().state)}><button onClick={()=>operate("cancel")}>Cancel action</button></Show>
            <Show when={row().state==="unknown"}><p class="warning">Check the receiver before resolving. This records your observation without sending another call.</p>
              <label>Observed outcome<select value={outcome()} onChange={e=>observe(e.currentTarget.value)}><option>confirmed</option><option>rejected</option></select></label>
              <button onClick={()=>operate("reconcile",{outcome:outcome()})}>Save observation</button></Show>
            <Show when={row().state==="complete"}><button onClick={()=>{choose(row().name);record(row().receipt);select("replay");lane("operator");identify("copy"+Date.now());selectRun(row().scope.run);as(row().scope.actor)}}>Prepare replay</button>
              <small>Replays need a retained result and identical input. A miss ends the operation.</small></Show>
            <details><summary>Inspect receipt</summary><pre>{pretty(row())}</pre></details>
          </Panel>}</Show>
          <Panel title="Recent receipts" tools={<span class="tag">{data().receipts.length}</span>}>
            <For each={data().receipts} fallback={<div class="svc-empty"><b>No calls yet</b><small>Run a fixture or review an action proposed by an assistant.</small></div>}>{v=>
              <button class="svc-item" aria-pressed={v.receipt===result()?.receipt} onClick={()=>void p.work(()=>inspect(v.receipt))}>
                <Icon name={v.state==="complete"?"check":v.state==="pending"?"clock":"alert"}/><span class="stretch"><b>{v.name} · {v.id}</b><small>{v.scope.run} · {label(v.state)}</small></span><code>{v.status}</code>
              </button>}</For>
          </Panel>
        </div>
      </div>
    </div>}</Show>
  </Show>
}
