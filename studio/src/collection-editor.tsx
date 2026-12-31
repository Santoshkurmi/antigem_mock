import {For,Show,createSignal} from "solid-js"
import {type Dict,methods} from "./service-types"
import {type Draft,blank,resolveDraft} from "./client-request"
import {pretty} from "./doc"
import {Icon} from "./icons"

type Values=Record<string,string>
type Pair=[string,string]
type Request={method:string;url:string;path?:Values;variables?:Values;query?:Pair[];headers?:Pair[];timeout_ms?:number;
  body?:{kind:string;value?:unknown;media?:string;fields?:Pair[];parts?:Draft["parts"];base64?:string}}
export type Step={id:string;folder?:string;description?:string;status:number;request:Request;auth?:string;tags?:string[];depends?:string[];
  capture?:Dict;next?:string;wait_ms?:number;max_visits?:number;checks?:Dict[];branch?:Dict;examples?:Dict[]}
export type Collection={schema:string;id:string;binding?:string;service:string;description?:string;tags?:string[];
  variables?:Values;environments:Record<string,Values>;folders?:{id:string;title:string;parent?:string;auth?:string}[];
  start:string;setup?:string[];teardown?:string[];steps:Step[]}
export type Outcome={id:number;state:string;step?:string;digest:string;completed:number;rows:number;passed:boolean;iteration?:number;
  reconcile:boolean;checkpoint?:string;error?:string;runs:string[];environment:string;results:{
    step:string;phase:string;iteration:number;visit:number;passed:boolean;status?:number;expected?:number;error?:string;recovered?:boolean;
    assertions?:{field:string;source:string;expected:unknown;actual:unknown;passed:boolean}[];observed?:Dict;captured?:string[]}[]}
const strings=(v:string)=>v.split(",").map(x=>x.trim()).filter(Boolean)
export function fromClient(d:Draft):{service:string;request:Request}{
  if(d.auth!=="none"||d.cookies.length||d.key_id!==undefined)throw new Error("Clear the request’s credentials, key ID and cookies before saving it. Bind a local test identity in the collection.")
  const match=/^\/services\/v1\/([\w-]+)(\/.*)$/.exec(d.url)
  if(!match)throw new Error("Choose a simulator route in the HTTP editor.")
  const input=resolveDraft(d,false).request as Dict
  const request=Object.fromEntries(Object.entries(input).filter(([k,v])=>
    !["auth","keep","cookies","key_id"].includes(k)&&v!==undefined&&(!Array.isArray(v)||v.length))) as Request
  request.url=match[2]!
  return {service:match[1]!,request}
}
function openRequest(service:string,r:Request):Draft{
  const body=r.body
  return {...blank(),method:r.method,url:"/services/v1/"+service+r.url,path:Object.entries(r.path??{}),
    query:r.query??[],headers:r.headers??[],variables:Object.entries(r.variables??{}),timeout_ms:r.timeout_ms??5000,
    kind:body?.kind??"empty",fields:body?.fields??[],parts:body?.parts??[],media:body?.media??"application/octet-stream",
    data:body?.kind==="json"?pretty(body.value):body?.base64??String(body?.value??"")}
}
export const role=(c:Collection,id:string)=>c.setup?.includes(id)?"Setup":c.teardown?.includes(id)?"Teardown":id===c.start?"Start":"Step"
export function Editor(p:{c:Collection;index:number;draft:Draft;change:(next:Collection)=>void;issue:(s:string)=>void;open:(v:Draft)=>void}){
  const step=()=>p.c.steps[p.index]!
  const [capture,save]=createSignal("saved")
  const [field,setField]=createSignal("id")
  const [source,pick]=createSignal("json")
  function update(delta:Partial<Step>){p.change({...p.c,steps:p.c.steps.map((s,i)=>i===p.index?{...s,...delta}:s)})}
  function request(delta:Partial<Request>){update({request:{...step().request,...delta}})}
  function replace(){
    try{
      const current=fromClient(p.draft)
      if(current.service!==p.c.service)throw new Error("The active HTTP request belongs to another service.")
      update({request:current.request})
    }catch(e){p.issue((e as Error).message)}
  }
  return <div class="stack">
    <div class="pair"><b>{step().id}</b><span class="tag">{role(p.c,step().id)}</span></div>
    <div class="cluster">
      <select aria-label="Step method" class="narrow" value={step().request.method} onChange={e=>request({method:e.currentTarget.value})}>
        <For each={methods}>{m=><option>{m}</option>}</For></select>
      <input aria-label="Step path" class="stretch svc-path" value={step().request.url} onInput={e=>request({url:e.currentTarget.value})}/>
    </div>
    <div class="cluster"><button onClick={()=>p.open(openRequest(p.c.service,step().request))}>Open in HTTP editor <Icon name="arrow"/></button>
      <button onClick={replace}>Use current HTTP request</button></div>
    <label>Description<input value={step().description??""} onInput={e=>update({description:e.currentTarget.value})}/></label>
    <div class="two">
      <label>Expected status<input type="number" min={100} max={599} value={step().status} onInput={e=>update({status:e.currentTarget.valueAsNumber})}/></label>
      <label>Folder<select value={step().folder??""} onChange={e=>update({folder:e.currentTarget.value||undefined})}>
        <option value="">Root</option><For each={p.c.folders}>{v=><option value={v.id}>{v.title}</option>}</For></select></label>
      <label>Authorization<select value={step().auth??""} onChange={e=>update({auth:e.currentTarget.value||undefined})}>
        <option value="">Inherit</option><For each={["none","basic","key","cookie","bearer","refresh"]}>{v=><option>{v}</option>}</For></select></label>
      <label>Next request<select value={step().next??""} disabled={["Setup","Teardown"].includes(role(p.c,step().id))} onChange={e=>update({next:e.currentTarget.value||undefined})}>
        <option value="">Finish stage</option><For each={p.c.steps.filter(s=>!["Setup","Teardown"].includes(role(p.c,s.id)))}>{s=><option>{s.id}</option>}</For></select></label>
      <label>Wait before request (ms)<input type="number" min={0} max={30000} value={step().wait_ms??0} onInput={e=>update({wait_ms:e.currentTarget.valueAsNumber})}/></label>
      <label>Maximum visits<input type="number" min={1} max={12} value={step().max_visits??""} placeholder="1 by default" onInput={e=>update({max_visits:e.currentTarget.value?e.currentTarget.valueAsNumber:undefined})}/></label>
    </div>
    <label>Required steps<input placeholder="login, create" value={step().depends?.join(", ")??""} onChange={e=>update({depends:strings(e.currentTarget.value)})}/></label>
    <div class="stack svc-base">
      <b>Capture a value</b>
      <div class="svc-fields">
        <label>Source<select value={source()} onChange={e=>pick(e.currentTarget.value)}><option value="json">JSON</option><option value="header">Header</option><option value="event">First SSE event</option></select></label>
        <label>Field<input value={field()} onInput={e=>setField(e.currentTarget.value)}/></label>
        <label>Variable name<input value={capture()} onInput={e=>save(e.currentTarget.value)}/></label>
      </div>
      <button onClick={()=>update({capture:{...step().capture,[capture()]:{source:source(),field:field()}}})}><Icon name="plus"/>Save capture</button>
      <For each={Object.entries(step().capture??{})}>{([name,value])=><div class="pair"><code>{name} ← {JSON.stringify(value)}</code>
        <button class="bare" onClick={()=>{const v={...step().capture};delete v[name];update({capture:v})}}>Remove</button></div>}</For>
    </div>
    <Show when={step().checks||step().branch||step().examples}><details class="svc-fold"><summary>Checks, branches and examples</summary>
      <pre>{pretty({checks:step().checks,branch:step().branch,examples:step().examples})}</pre></details></Show>
  </div>
}
export function Results(p:{row:Outcome}){
  const passes=()=>p.row.results.filter(v=>v.passed).length
  return <div class="stack">
    <div class="cluster">
      <b class="badge" classList={{"svc-bad":p.row.state==="done"&&!p.row.passed}}>{p.row.state==="done"?(p.row.passed?"Passed":"Failed"):p.row.state}</b>
      <b>Run #{p.row.id}</b><span class="tag">{p.row.environment}</span>
      <small>{passes()} of {p.row.results.length} steps passed · {p.row.completed}/{p.row.rows} rows</small>
    </div>
    <Show when={p.row.step}><small>Current request · {p.row.step}</small></Show>
    <Show when={p.row.error}><p class="banner">{p.row.reconcile?"A mutation may have committed. Verify its stored receipt before continuing.":p.row.error?.replaceAll("_"," ")}</p></Show>
    <div class="client-outcomes">
      <For each={p.row.results}>{row=><details class="client-outcome">
        <summary><span class="badge" classList={{"svc-bad":!row.passed}}>{row.status??"Error"}</span> {row.step}
          <small> · Row {row.iteration+1} · {row.phase} {row.recovered?" · Recovered":""}</small>
        </summary>
        <Show when={row.error}><p class="warning">{row.error?.replaceAll("_"," ")} · expected HTTP {row.expected}</p></Show>
        <For each={row.assertions}>{a=><p class={a.passed?"svc-notice":"warning"}>{a.field||a.source} · expected {JSON.stringify(a.expected)}, received {JSON.stringify(a.actual)}</p>}</For>
        <Show when={row.captured?.length}><small>Captured {row.captured?.join(", ")}</small></Show>
        <Show when={Object.keys(row.observed??{}).length}><pre>{pretty(row.observed)}</pre></Show>
      </details>}</For>
    </div>
    <details><summary>Isolated runs and input digest</summary><pre>{pretty({runs:p.row.runs,digest:p.row.digest})}</pre></details>
  </div>
}
