import {For,Show,createSignal,onMount,onCleanup} from "solid-js"
import {type Api,download,errorText,label} from "./api"
import {Panel} from "./sections"
import {Icon} from "./icons"
import {pretty} from "./doc"
import type {Dict,Task,View} from "./service-types"
type Props={api:Api;view:View;work:Task;say:(v:string)=>void;issue:(v:string)=>void;busy:boolean;open:()=>void}
type Policy={service:string;run:string;actor:string;key_id:number;routes:string[];query:string[];headers:string[];limit:number;ttl_ms:number;request:string[];response:string[];synthetic:boolean}
type Row={id:number;route:string;revision:number;service:string;branch?:string;status:number;masked_inputs:number;masked_outputs:number;complete:boolean;elapsed_us:number}
type State={rejected:number;evicted:number;rows:Row[];pending?:{review:string;policy:Policy};session?:{remaining:number;policy:Policy}}
type Route={method:string;route:string;samples:number;p95_us?:number;incomplete:number;status:Dict;validation:Dict;unobserved_branches:string[];variants:Dict[]}
type Proposal={review:string;removed:string[];request:Dict;oracle:Dict;suite?:Dict}
type Packet={ticket:string;cursor:number;total:number;digest?:string;bundle?:Dict}
const split=(s:string)=>s.split(",").map(v=>v.trim()).filter(Boolean)
export default function Analysis(p:Props){
  const active=()=>p.view.active
  const [state,show]=createSignal<State>()
  const [coverage,report]=createSignal<{routes:Route[];unused:string[]}>()
  const [track,service]=createSignal(active()?.services.find(v=>v.kind==="http")?.id??"")
  const [run,session]=createSignal("trial")
  const [actor,subject]=createSignal("tester")
  const [advanced,configure]=createSignal("")
  const [ids,select]=createSignal<number[]>([])
  const [detail,display]=createSignal<Dict>()
  const [compare,inspect]=createSignal<Proposal>()
  const [result,handoff]=createSignal<Dict>()
  const [stage,setStage]=createSignal<Packet>()
  const [purge,confirm]=createSignal(false)
  const [external,load]=createSignal<Packet>()
  const [number,setNumber]=createSignal(1)
  const [tier,change]=createSignal("vip")
  const [reduce,minimize]=createSignal(true)
  const chosen=()=>state()?.session?.policy
  const expected=()=>p.view.revision
  const call=<T,>(action:string,args:Dict={})=>p.api.post<T>("service-traces",{action:"trace_"+action,...args})
  const setup=(name:string)=>{
    const profile=active()?.services.find(v=>v.id===name)
    const routes=profile?.document?.routes.map(v=>v.id)??[]
    return {routes,request:name==="pricing"?["tier","comment"]:[],response:name==="pricing"?["amount","currency","offer","reason"]:
      name==="inventory"?["item","available"]:[],query:name==="inventory"?["region"]:[],headers:[],key_id:1,limit:32,ttl_ms:120000}
  }
  const [routes,filter]=createSignal(setup(track()).routes.join(", "))
  const [inputs,request]=createSignal(setup(track()).request.join(", "))
  const [outputs,response]=createSignal(setup(track()).response.join(", "))
  function choose(name:string){
    service(name);filter(setup(name).routes.join(", "));request(setup(name).request.join(", "));response(setup(name).response.join(", "))
    configure("");report(undefined);select([]);clear()
  }
  function clear(){inspect(undefined);handoff(undefined);display(undefined)}
  async function refresh(){
    const v=await call<State>("status")
    show(v);select(ids().filter(id=>v.rows.some(r=>r.id===id)))
    if(track())report(await call("summary",{service:track()}))
  }
  onCleanup(()=>{const ticket=stage()?.ticket;if(ticket)void call("cancel",{ticket}).catch(()=>{})})
  onMount(()=>{if(active())void refresh().catch(e=>p.issue(errorText(e)))})
  function manage(action:string,fields:Dict={}){
    return p.work(async()=>{await call(action,{expected:expected(),...fields});setStage(undefined);clear();await refresh()})
  }
  async function review(){
    const policy:Policy={...setup(track()),...JSON.parse(advanced()||"{}"),service:track(),run:run(),actor:actor(),synthetic:true,
      routes:split(routes()),request:split(inputs()),response:split(outputs())}
    show(await call<State>("review",{expected:expected(),policy}))
    p.say("Review the scope and fields. Selected objects include nested fields.")
  }
  async function sample(){
    const policy=chosen()!
    const body={kind:"json",value:{tier:tier(),comment:"example"}}
    const req={url:"/services/v1/pricing/quote",method:"POST",key_id:policy.key_id,
      headers:[["X-Mock-Actor",policy.actor],["X-Mock-Run",policy.run],["X-Mock-Version",String(expected())]],body}
    const {id}=await p.api.post<{id:number}>("service-client",{action:"client_send",request:req})
    for(let i=0;i<100;i++){
      const row=await p.api.post<{state:string;status:number}>("service-client",{action:"client_result",id})
      if(row.state!=="pending"){p.say("Quote · "+(row.status??row.state));await refresh();return}
      await new Promise(v=>setTimeout(v,30))
    }
    p.issue("Check this request in API Client.")
  }
  function toggle(id:number){
    clear();select(v=>v.includes(id)?v.filter(n=>n!==id):[...v,id])
  }
  const pair=()=>({first:ids()[0],second:ids()[1]})
  function analyze(op:string,params:Dict){
    void p.work(async()=>{clear();display(await call(op,params))})
  }
  async function extract(reviewed?:string){
    const v=await call<Proposal>("extract",{...pair(),expected:expected(),reduce:reduce(),reviewed})
    inspect(v);handoff(v.suite)
  }
  async function advance(){
    const packet=await call<Packet>("next",{ticket:stage()?.ticket,cursor:stage()?.cursor})
    if(packet.bundle){download("trace-examples.json",{bundle:packet.bundle,digest:packet.digest});setStage(undefined)}
    else setStage(packet)
  }
  return <Show when={active()} fallback={<Panel title="Trace analysis"><p>Activate Quote analysis to compare synthetic HTTP outcomes.</p></Panel>}>
    <div class="stack">
      <div class="svc-strip">
        <div><b>Trace analysis</b><small>{state()?.rows.length??0} retained · {state()?.rejected??0} rejected · {state()?.evicted??0} evicted</small></div>
        <div class="cluster"><button onClick={()=>void p.work(refresh)}><Icon name="reload"/>Refresh traces</button>
          <Show when={chosen()}><button onClick={()=>void manage("stop")}>Stop capture</button></Show>
          <button class="destructive" onClick={()=>confirm(true)}>Purge traces</button></div>
      </div>
      <Show when={purge()}><div class="cluster warning">Stop capture and delete this project’s trace examples?
        <button onClick={()=>{confirm(false);load(undefined);void manage("purge")}}>Confirm purge</button><button onClick={()=>confirm(false)}>Go back</button></div></Show>
      <div class="two">
        <div class="stack">
          <Panel title="Synthetic capture" tools={<span class="tag">{chosen()?state()?.session?.remaining+" remaining":"Off"}</span>}>
            <label>Trace service<select value={track()} onChange={e=>choose(e.currentTarget.value)}>
              <For each={active()?.services.filter(v=>v.kind==="http")}>{s=><option>{s.id}</option>}</For></select></label>
            <div class="two"><label>Capture run<input value={run()} onInput={e=>session(e.currentTarget.value)}/></label>
              <label>Capture actor<input value={actor()} onInput={e=>subject(e.currentTarget.value)}/></label></div>
            <label>Route IDs<input value={routes()} onInput={e=>filter(e.currentTarget.value)}/></label>
            <label>Request fields<input value={inputs()} onInput={e=>request(e.currentTarget.value)}/></label>
            <label>Response fields<input value={outputs()} onInput={e=>response(e.currentTarget.value)}/></label>
            <details><summary>Query, headers, key, lifetime and limit</summary>
              <label>Capture options<textarea class="code-input" rows="4" placeholder={pretty({query:setup(track()).query,headers:[],key_id:1,ttl_ms:120000,limit:32})}
                value={advanced()} onInput={e=>configure(e.currentTarget.value)}/></label></details>
            <button disabled={p.busy||!track()} onClick={()=>void p.work(review)}>Review capture</button>
            <small>Use synthetic values only. An empty field list retains no values from that object.</small>
            <Show when={state()?.pending}>{v=><div class="stack"><b>Host decision</b><pre>{pretty(v().policy)}</pre><code>{v().review}</code>
              <div class="cluster"><button class="primary" onClick={()=>void manage("decide",{reviewed:v().review,approve:true})}>Approve capture</button>
                <button onClick={()=>void manage("decide",{reviewed:v().review,approve:false})}>Reject capture</button></div></div>}</Show>
            <Show when={chosen()}>{v=><div class="stack">
              <code>{v().service} · X-Mock-Run {v().run} · X-Mock-Actor {v().actor}</code>
              <Show when={v().service==="pricing"&&v().routes.includes("quote")}><div class="cluster">
                <label class="stretch">Sample tier<select value={tier()} onChange={e=>change(e.currentTarget.value)}>
                  <For each={["vip","ordinary","europe","blocked"]}>{v=><option>{v}</option>}</For></select></label>
                <button class="client-align" disabled={p.busy} onClick={()=>void p.work(sample)}>Send quote</button>
              </div></Show>
            </div>}</Show>
          </Panel>
          <Panel title="Coverage">
            <small>Current revision · producer latency · retained samples only</small>
            <For each={coverage()?.routes}>{v=><details><summary>{v.method} {v.route} · {v.samples} {v.samples===1?"sample":"samples"} · p95 {v.p95_us??"—"} µs</summary>
              <pre>{pretty(v)}</pre></details>}</For>
            <small>Unused routes · {coverage()?.unused.join(", ")||"None"}</small>
          </Panel>
        </div>
        <div class="stack">
          <Panel title="Captured requests" tools={<span class="tag">{ids().length} selected</span>}>
            <small>For a comparison, select the baseline first and the changed result second.</small>
            <div class="client-outcomes"><For each={state()?.rows} fallback={<div class="svc-empty"><b>Waiting for examples</b>
              <small>Approve a capture and send requests matching its run and actor.</small></div>}>{v=>
              <button class="svc-item" disabled={!v.complete} aria-pressed={ids().includes(v.id)} onClick={()=>toggle(v.id)}>
                <span class="badge" classList={{bad:!v.complete||v.status>=400}}>{v.complete?v.status:"Partial"}</span>
                <span class="stretch"><b>#{v.id} · {v.route} · r{v.revision}</b><small>{v.branch??"Default"} · {v.masked_inputs+v.masked_outputs} omitted</small></span>
                <Show when={ids().includes(v.id)}><b>Pick {ids().indexOf(v.id)+1}</b></Show>
              </button>}</For></div>
            <div class="cluster">
              <button disabled={ids().length!==1} onClick={()=>analyze("inspect",{id:ids()[0]})}>Inspect trace</button>
              <button disabled={ids().length!==1} onClick={()=>analyze("play",{id:ids()[0]})}>Replay offline</button>
              <button disabled={!ids().length} onClick={()=>analyze("infer",{ids:ids()})}>Infer fields</button>
              <button disabled={ids().length!==2} onClick={()=>analyze("compare",pair())}>Compare pair</button>
            </div>
            <Show when={ids().length===2}><label class="svc-check"><input type="checkbox" checked={reduce()} onChange={e=>{minimize(e.currentTarget.checked);clear()}}/>Minimize with a dry run</label>
              <button onClick={()=>void p.work(()=>extract())}>Review regression</button></Show>
            <Show when={stage()} fallback={<button disabled={!ids().length} onClick={()=>void p.work(async()=>{setStage(await call("export",{ids:ids()}))})}>Prepare trace export</button>}>{job=>
              <div class="cluster"><small>{job().cursor} of {job().total}</small><button onClick={()=>void p.work(advance)}>Export next four</button>
                <button onClick={()=>void p.work(async()=>{await call("cancel",{ticket:job().ticket});setStage(undefined)})}>Cancel export</button></div>}</Show>
          </Panel>
          <Show when={compare()}>{v=><Panel title="Review expected outcome">
            <small>Check whether the earlier response is still the right expectation for these inputs. Removed · {v().removed.join(", ")||"Nothing"}</small><pre>{pretty(v().request)}</pre><pre>{pretty(v().oracle)}</pre>
            <code>{v().review}</code>
            <Show when={result()} fallback={<button onClick={()=>void p.work(()=>extract(v().review))}>Accept as suite draft</button>}>{doc=>
              <button class="primary" onClick={()=>{p.api.drafts.set("suite-offer-"+active()?.id,doc());p.open()}}>Open in Suites</button>}</Show>
          </Panel>}</Show>
          <Show when={detail()}>{v=><Panel title="Analysis result">
            <Show when={Array.isArray(v().data)}><For each={v().data as {field:string;kind:string}[]}>{field=>
              <div class="client-record"><b>{field.field}</b><span class="tag">{label(field.kind)}</span></div>}</For></Show>
            <pre>{pretty(v())}</pre>
          </Panel>}</Show>
          <Panel title="Replay an export">
            <label>Trace packet<input type="file" accept=".json" onChange={e=>{const f=e.currentTarget.files?.[0];if(f)void p.work(async()=>{
              if(f.size>1048576){p.issue("Choose a smaller packet.");return}
              load(JSON.parse(await f.text()));clear()
            })}}/></label>
            <label>Record ID<input type="number" min="1" value={number()} onInput={e=>setNumber(e.currentTarget.valueAsNumber)}/></label>
            <button disabled={!external()} onClick={()=>analyze("play_bundle",{id:number(),bundle:external()?.bundle,digest:external()?.digest})}>Check packet offline</button>
          </Panel>
        </div>
      </div>
    </div>
  </Show>
}
