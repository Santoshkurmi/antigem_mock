import {For,Show,Index,createSignal,createMemo,onCleanup,onMount} from "solid-js"
import {type Context,Panel} from "./sections"
import {artifact,download,errorText,label} from "./api"
import {pretty} from "./doc"
import {Icon} from "./icons"
import {type View,type Dict} from "./service-types"
import {type Draft,resolveDraft} from "./client-request"
type Step={id:string;status:number|null;request:{method:string;url:string}}
type Case={id:string;service?:string;steps?:Step[];collection?:{steps:Step[];service:string};assertions?:Record<string,Dict>}
type Suite={schema:string;id:string;seed:number;environment:string;cases:Case[]}
type Profile={waves:number;lanes:number;warmup:number;deadline_ms:number;min_rps:number;p95_us:number}
type Measurement={received:number;requested:number;rps:number;dispatch_us:{p95?:number};client_us:{p95?:number;p99?:number};within_budget:boolean;limits_failed:string[];warmup_cases:number}
const base:Profile={waves:4,lanes:2,warmup:1,deadline_ms:9000,min_rps:2,p95_us:1500000}
const ranges=[["lanes","Parallel lanes"],["warmup","Warmup waves"],["waves","Measured waves"],["deadline_ms","Deadline (ms)"],["p95_us","Maximum p95 (µs)"],["min_rps","Minimum requests/s"]] as const
type Plan={profile?:Profile;review:string;digest:string;order:string[];command:string;selected:number;available:number;seed:number;revision:number;writes_in_suite:number}
type Difference={code:string;path:string;actual:unknown;expected:unknown;step?:string}
type Row={id:string;case?:string;wave?:number;lane?:number;negative:boolean;passed:boolean;elapsed_us:number;attempt:number;difference?:Difference;
  steps:{step:string;status:number;phase:string;elapsed_us:number;attempts:number;recovered:boolean;bookmark:string}[]}
type Report=Plan&{measurement?:Measurement;phase?:string;id:number;state:string;completed:number;passed:boolean;results:Row[];current?:{step:string};error?:string}
const time=(us?:number)=>us===undefined?"—":us<1000?us+" µs":(us/1000).toFixed(2)+" ms"
const formats={json:"application/json",text:"text/plain",junit:"application/xml",markdown:"text/markdown"}
const ext={json:"json",text:"txt",junit:"xml",markdown:"md"}
const sampleSchema={type:"object",required:["price"],properties:{price:{type:"integer",minimum:1,maximum:5000}}}
export default function Suites(p:Context&{project:View;draft:Draft}){
  const key="suite-"+p.project.active?.id
  const offerKey="suite-offer-"+p.project.active?.id
  const [offer,propose]=createSignal(p.api.drafts.get(offerKey) as Suite|undefined)
  const [source,write]=createSignal(String(p.api.drafts.get(key)??""))
  const [template,choose]=createSignal(p.project.active?.services.some(s=>s.id==="inventory")?"inventory":"shop")
  const [index,select]=createSignal(0)
  const [position,step]=createSignal(0)
  const [only,focus]=createSignal("")
  const [part,shard]=createSignal(1)
  const [total,count]=createSignal(1)
  const [review,plan]=createSignal<Plan>()
  const [report,display]=createSignal<Report>()
  const [error,issue]=createSignal("")
  const [notice,say]=createSignal("")
  const [format,file]=createSignal<keyof typeof formats>("junit")
  const [measure,enable]=createSignal(false)
  const [profile,setProfile]=createSignal(base)
  const [other,previous]=createSignal(1)
  const [comparison,compare]=createSignal<{comparable:boolean;rate_ratio?:number;missing:string[]}>()
  const [busy,lock]=createSignal(false)
  const [path,at]=createSignal("/api/products")
  const [service,bind]=createSignal(p.project.active?.services[0]?.id??"shop")
  const [schema,definition]=createSignal(pretty(sampleSchema))
  const [sample,value]=createSignal(pretty({price:500}))
  const [handles,credentials]=createSignal("")
  const [field,pointer]=createSignal("/total_cents")
  const [expected,want]=createSignal("1120")
  const suite=createMemo(()=>{try{return JSON.parse(source()) as Suite}catch{return undefined}})
  const tests=()=>Array.isArray(suite()?.cases)?suite()!.cases.filter(v=>v&&typeof v.id==="string"):[]
  const test=()=>tests()[index()]
  const steps=()=>{const rows=test()?.steps??test()?.collection?.steps;return Array.isArray(rows)?rows.filter(v=>!!v&&typeof v.id==="string"&&v.request):[]}
  const current=()=>steps()[position()]
  const active=()=>report()?.state==="running"
  const call=<T,>(op:string,data:Dict={})=>p.api.post<T>("service-client",{action:"client_suite_"+op,...data})
  let closed=false
  const fail=(e:unknown)=>e instanceof SyntaxError?"Check the JSON syntax.":errorText(e)
  async function work(job:()=>Promise<void>){
    if(busy())return
    lock(true);issue("");say("")
    try{await job()}catch(e){issue(fail(e))}finally{lock(false)}
  }
  function clear(){plan(undefined);say("");issue("")}
  function edit(text:string){write(text);p.api.drafts.set(key,text);clear()}
  function replace(s:Suite){edit(pretty(s));focus("");shard(1);count(1);step(0);select(0)}
  async function starter(){replace((await call<{suite:Suite}>("template",{name:template()})).suite)}
  onMount(()=>{
    if(!source())void work(starter)
    const previous=p.api.drafts.get(key+"-report") as Report|undefined
    if(previous){
      display(previous)
      if(previous.state==="running")void poll(previous.id).catch(e=>{issue(fail(e));display(undefined)})
    }
  })
  onCleanup(()=>{closed=true})
  function batch(){
    return {expected:p.project.revision,profile:measure()?profile():undefined,suite:JSON.parse(source()),bindings:handles()?JSON.parse(handles()):{},
      only:only()||undefined,shard:only()?undefined:{index:part(),total:total()}}
  }
  async function validate(){
    clear();const v=await call<Plan>("validate",{batch:batch()});plan(v)
    say("Plan checked · "+v.selected+(v.selected===1?" case":" cases")+" selected")
  }
  async function poll(id:number){
    const next=await call<Report>("status",{id})
    if(closed||id!==report()?.id)return
    display(next);p.api.drafts.set(key+"-report",next)
    if(next.state==="running")setTimeout(()=>void poll(id).catch(e=>issue(fail(e))),150)
  }
  async function run(){
    compare(undefined)
    const v=await call<Report>("run",{batch:batch(),reviewed:review()!.review})
    display(v);p.api.drafts.set(key+"-report",v);void poll(v.id).catch(e=>issue(fail(e)))
  }
  async function restore(){
    const original=await call<{suite:Suite;profile?:Profile}>("restore",{id:report()?.id})
    replace(original.suite);enable(!!original.profile);setProfile(original.profile??base)
    say("Restored the suite definition. Bindings stay private.")
  }
  async function exportReport(){
    const type=format()
    const v=await call<{text:string}>("report",{id:report()?.id,format:type})
    artifact("suite-"+report()?.id+"."+ext[type],formats[type],v.text)
  }
  async function generate(){
    const answer=await call<{suite:Suite}>("boundary",{service:service(),schema:JSON.parse(schema()),sample:JSON.parse(sample()),path:path()})
    replace(answer.suite)
    say("Boundary draft created. Supply an independent status for each case.")
  }
  function request(){
    const d=p.draft,match=d.url.match(/^\/services\/v1\/([\w-]+)(\/.*)$/)
    if(!match||d.auth!=="none"||d.cookies.length||d.key_id||d.headers.some(([k])=>/key|cookie|auth|token/i.test(k))){
      issue("Use a local service request without credentials.");return
    }
    try{
      const r=resolveDraft(d,false).request
      delete r.auth;delete r.key_id;delete r.keep;delete r.cookies
      replace({schema:"antigem.api-suite/v1",id:"custom",environment:"local",seed:137,cases:[{
        id:"request",service:match[1],steps:[{id:"send",status:null,request:{...r,url:match[2]!,method:d.method}}]}]})
      say("Set the expected status before checking this request.")
    }catch(e){issue(fail(e))}
  }
  function patch(fn:(c:Case,s:Step)=>void){
    try{
      const doc=structuredClone(suite()!)
      const c=doc.cases[index()]!
      fn(c,(c.steps??c.collection!.steps)[position()]!)
      edit(pretty(doc))
    }catch{issue("Check the selected step and expected JSON value.")}
  }
  return <Show when={p.project.active} fallback={<Panel title="API suites"><p>Activate a service in API Studio to run its tests.</p></Panel>}>
    <div class="stack">
      <Show when={offer()}>{v=><div class="svc-strip"><div><b>Reviewed regression</b><small>Load the proposed definition to replace this editor draft.</small></div>
        <button onClick={()=>{replace(v());p.api.drafts.delete(offerKey);propose(undefined)}}>Load regression</button></div>}</Show>
      <div class="cluster">
        <label class="stretch">Suite example<select value={template()} onChange={e=>choose(e.currentTarget.value)}>
          <option value="shop">Shop with flows · checkout</option><option value="inventory">Inventory · matrix</option></select></label>
        <button class="client-align" onClick={()=>void work(starter)}>Load suite</button>
        <button class="client-align" onClick={request}>Use HTTP draft</button>
        <button class="client-align" onClick={()=>void work(validate)} disabled={busy()||active()}>Check plan</button>
        <Show when={active()} fallback={<button class="primary client-align" onClick={()=>void work(run)} disabled={!review()||busy()}><Icon name="play"/>Run suite</button>}>
          <button class="destructive client-align" onClick={()=>void work(async()=>{await call("cancel",{id:report()!.id})})}>Cancel suite</button></Show>
      </div>
      <Show when={error()}><p class="warning" role="alert">{error()}</p></Show>
      <Show when={notice()}><div class="svc-notice" role="status">{notice()}</div></Show>
      <div class="two">
        <div class="stack">
          <div class="box inset stack">
            <label class="svc-check"><input type="checkbox" checked={measure()} onChange={e=>{enable(e.currentTarget.checked);clear()}}/>Measure performance</label>
            <Show when={measure()}>
              <div class="two"><For each={ranges}>{([name,title])=><label>{title}<input type="number" min="0" value={profile()[name]}
                onInput={e=>{setProfile({...profile(),[name]:e.currentTarget.valueAsNumber});clear()}}/></label>}</For></div>
              <small>Each lane runs the selected suite in fresh state. Warmup traffic is excluded from latency and throughput. Private host actions disable this profile.</small>
              <div class="cluster"><button onClick={()=>{setProfile(base);clear()}}>Restore defaults</button><button onClick={()=>download("performance.json",profile())}>Export profile</button></div>
            </Show>
          </div>
          <Panel title="Case editor" tools={<span class="tag">{suite()?.id} · {tests().length} definitions</span>}>
            <div class="two"><label>Case<select value={index()} onChange={e=>{select(+e.currentTarget.value);step(0)}}>
              <For each={tests()}>{(v,i)=><option value={i()}>{v.id}</option>}</For></select></label>
            <label>Step<select value={position()} onChange={e=>step(+e.currentTarget.value)}><For each={steps()}>{(v,i)=>
              <option value={i()}>{v.id}</option>}</For></select></label></div>
            <Show when={current()}>{v=><>
              <div class="svc-item"><span class="svc-method">{v().request.method}</span><code>{v().request.url}</code></div>
              <div class="two"><label>Expected status<input type="number" min="100" max="599" value={v().status??""}
                onChange={e=>{const n=e.currentTarget.valueAsNumber;patch((_,s)=>s.status=n)}}/></label>
                <label class="svc-check client-align"><input type="checkbox" checked={!!test()?.assertions?.[v().id]?.no_effects}
                  onChange={e=>{const checked=e.currentTarget.checked;patch((c,s)=>((c.assertions??={})[s.id]??={}).no_effects=checked)}}/>No writes</label></div>
              <div class="two"><label>JSON pointer<input value={field()} onInput={e=>pointer(e.currentTarget.value)}/></label>
              <label>Expected JSON<input value={expected()} onInput={e=>want(e.currentTarget.value)}/></label></div>
              <button onClick={()=>patch((c,s)=>{const a=(c.assertions??={})[s.id]??={};a.json={...(a.json as Dict),[field()]:JSON.parse(expected())}})}>Set field check</button>
              <Show when={test()?.assertions?.[v().id]}><pre>{pretty(test()?.assertions?.[v().id])}</pre></Show>
            </>}</Show>
            <details><summary>Suite source and matrix</summary>
              <label>Suite JSON<textarea class="code-input" rows="14" value={source()} onInput={e=>edit(e.currentTarget.value)}/></label>
              <small>Each row starts with fresh state. Reports exclude headers, raw responses and identity bindings.</small>
            </details>
          </Panel>
          <Panel title="Run selection">
            <label>Only case row<input value={only()} placeholder="All cases" onInput={e=>{focus(e.currentTarget.value);clear()}}/></label>
            <div class="two"><label>Shard<input type="number" min="1" disabled={!!only()} value={part()} onInput={e=>{shard(e.currentTarget.valueAsNumber);clear()}}/></label>
              <label>Total shards<input type="number" min="1" max="16" disabled={!!only()} value={total()} onInput={e=>{count(e.currentTarget.valueAsNumber);clear()}}/></label></div>
            <label>Private binding map<input type="password" autocomplete="off" placeholder="Optional JSON alias map" value={handles()} onInput={e=>{credentials(e.currentTarget.value);clear()}}/></label>
          </Panel>
          <details class="box inset"><summary>Generate boundary cases</summary><div class="stack">
            <label>Boundary service<input value={service()} onInput={e=>bind(e.currentTarget.value)}/></label>
            <label>POST path<input value={path()} onInput={e=>at(e.currentTarget.value)}/></label>
            <label>Input schema<textarea class="code-input" rows="7" value={schema()} onInput={e=>definition(e.currentTarget.value)}/></label>
            <label>Valid sample<textarea class="code-input" rows="3" value={sample()} onInput={e=>value(e.currentTarget.value)}/></label>
            <button onClick={()=>void work(generate)}>Create boundary draft</button>
          </div></details>
        </div>
        <div class="stack">
          <Show when={report()}>{v=><Panel title={"Suite #"+v().id} tools={<span class="tag">{label(v().state)}</span>}>
            <div class="pair" role="status"><b>{v().passed?"Suite passed":active()?"Running "+(v().current?.step??""):"Suite "+label(v().error??"failed")}</b>
              <span>{v().completed} of {v().selected} {v().selected===1?"case":"cases"}</span></div>
            <div class="client-time"><progress aria-label="Completed cases" max={v().selected} value={v().completed}/></div>
            <Show when={v().phase&&active()}><small>{label(v().phase!)}</small></Show>
            <Show when={v().measurement}>{m=><>
              <div class="pair"><b>{m().received}/{m().requested} requests</b>
                <span class="badge" classList={{bad:!m().within_budget}}>{m().within_budget?"Within budget":"Over budget"}</span></div>
              <div class="svc-flow"><span>{m().rps.toFixed(1)} req/s</span><span>Client p95 {time(m().client_us.p95)}</span><span>Dispatch p95 {time(m().dispatch_us.p95)}</span></div>
              <small>{m().warmup_cases} warmup cases · Client p99 {time(m().client_us.p99)}</small>
              <Show when={m().limits_failed.length}><p class="warning">Failed checks · {m().limits_failed.join(", ")}</p></Show>
              <div class="cluster"><label class="stretch">Earlier job<input type="number" min="1" value={other()} onInput={e=>{previous(e.currentTarget.valueAsNumber);compare(undefined)}}/></label>
                <button class="client-align" disabled={v().id===other()} onClick={()=>void work(async()=>{compare(await call("compare",{first:other(),second:v().id}))})}>Compare rates</button></div>
              <Show when={comparison()}>{r=><b>{r().comparable?"Relative throughput "+r().rate_ratio?.toFixed(2)+"×":"Incomplete or different schedule · "+r().missing.length+" missing"}</b>}</Show>
              <details><summary>Timing distributions</summary><pre>{pretty(m())}</pre></details>
            </>}</Show>
            <div class="client-outcomes"><Index each={v().results}>{row=>
              <details class="client-outcome"><summary><span class="badge" classList={{bad:!row().passed}}>{row().passed?row().negative?"Detected":"Pass":"Fail"}</span>
                {row().case??row().id} <Show when={row().lane}>· wave {row().wave} · lane {row().lane} </Show>· {(row().elapsed_us/1000).toFixed(1)} ms</summary>
                <div class="stack">
                  <Show when={row().difference}>{d=><div class="stack"><b>{d().step} · {label(d().code)} {d().path}</b>
                    <code>Expected {JSON.stringify(d().expected)}, received {JSON.stringify(d().actual)}</code></div>}</Show>
                  <For each={row().steps}>{s=><div class="client-record"><b>{s.phase} · {s.step} · {s.status}</b>
                    <small>{s.bookmark} · {s.attempts??0} {s.attempts===1?"attempt":"attempts"} {s.recovered?"· Receipt verified":""}</small></div>}</For>
                  <button disabled={active()} onClick={()=>void work(async()=>{await restore();enable(false);focus(row().case??row().id);await validate()})}>Select {row().id} for rerun</button>
                </div>
              </details>}</Index></div>
            <div class="cluster"><label class="stretch">Report format<select value={format()} onChange={e=>file(e.currentTarget.value as keyof typeof formats)}>
              <For each={Object.keys(formats)}>{v=><option value={v}>{v.toUpperCase()}</option>}</For></select></label>
              <button class="client-align" onClick={()=>void work(exportReport)}>Export report</button>
              <button class="client-align" onClick={()=>void work(restore)}>Restore suite</button></div>
          </Panel>}</Show>
          <Panel title="Execution plan" tools={<span class="tag">Local only</span>}>
            <Show when={review()} fallback={<div class="svc-empty"><b>Check a plan before running</b><small>Review the case order and expected results independently.</small></div>}>{v=><>
              <div class="svc-flow"><span>Revision {v().revision}</span><span>Seed {v().seed}</span><span>{v().selected} selected</span></div>
              <small>{v().writes_in_suite} write steps across all definitions</small>
              <Show when={v().profile}>{perf=><b>{perf().lanes} lanes × {perf().waves} measured waves + {perf().warmup} warmup</b>}</Show>
              <div class="cluster"><For each={v().order}>{name=><span class="tag">{name}</span>}</For></div>
              <code class="svc-command">{v().command}</code>
              <button onClick={()=>download("api-suite.json",suite())}>Export suite</button>
            </>}</Show>
          </Panel>
        </div>
      </div>
    </div>
  </Show>
}
