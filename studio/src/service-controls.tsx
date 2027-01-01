import {For,Index,Show,createSignal,onMount} from "solid-js"
import {ServiceCatalog} from "./service-catalog"
import type {Api} from "./api"
import {download,every} from "./api"
import {pretty} from "./doc"
import {Panel} from "./sections"
import {operation,type Desk,type Dict,type Job,type Task,type View,type History,type Rule} from "./service-types"

type Common={api:Api;work:Task;notice:(s:string)=>void;issue:(s:string)=>void}
export function Access(p:Common&{busy:()=>boolean}){
  const [desk,setDesk]=createSignal<Desk>()
  const [name,setName]=createSignal("assistant")
  const [preset,setPreset]=createSignal("")
  const [scopes,setScopes]=createSignal(["read","draft","test"])
  const [review,setReview]=createSignal(true)
  const [ttl,setTtl]=createSignal(600)
  const [calls,setCalls]=createSignal(50)
  const cmd=async(command:string,values:Dict={})=>{
    ++sequence
    const v=await p.api.post<Desk>("service-operators",{command,expected:desk()?.revision,...values})
    setDesk(v)
    if(command!=="status")p.notice(command==="grant"?"Grant saved. Launch the named operator.":command==="approve"?"Approved this exact action once.":"Access revoked.")
  }
  let sequence=0
  const refresh=async()=>{
    const request=++sequence
    const current=await p.api.post<Desk>("service-operators",{command:"status"})
    if(request===sequence&&current.revision>=(desk()?.revision??0))setDesk(current)
  }
  onMount(()=>void p.work(refresh))
  every(2000,()=>{if(!p.busy())void refresh().catch(()=>{})})
  return <div class="stack">
    <div class="two">
      <Panel title="Delegate a task">
        <p>Choose exactly what a named local assistant can do in this session. Keep the ready file private.</p>
        <div class="svc-fields">
          <label>Assistant name<input value={name()} onInput={e=>setName(e.currentTarget.value)}/></label>
          <label>Seconds<input type="number" min={1} max={3600} value={ttl()} onInput={e=>setTtl(e.currentTarget.valueAsNumber)}/></label>
          <label>Call limit<input type="number" min={1} max={512} value={calls()} onInput={e=>setCalls(e.currentTarget.valueAsNumber)}/></label>
        </div>
        <label>Role preset<select value={preset()} disabled={p.busy()||!desk()} onChange={e=>setPreset(e.currentTarget.value)}>
          <option value="">Custom scopes</option><For each={desk()?.presets}>{role=><option value={role}>{role}</option>}</For>
        </select></label>
        <Show when={preset()}><p>{({
          inspector:"Read selected status summaries and templates.",
          designer:"Create, edit, validate and activate local designs. Prepare documentation and reviewed Git changes.",
          tester:"Run local suites on private copies, check results, cancel jobs and export reports.",
          runner:"Run local collections in isolated copies using temporary synthetic identity bindings.",
          publisher:"Fetch, compare and request a reviewed transfer to the selected repository."
        } as Record<string,string>)[preset()]}</p></Show>
        <Show when={!preset()}><div class="svc-grants"><For each={desk()?.capabilities}>{scope=>
          <label class="svc-check"><input type="checkbox" checked={scopes().includes(scope)} onChange={e=>setScopes(s=>e.currentTarget.checked?[...s,scope]:s.filter(x=>x!==scope))}/>{scope}</label>}</For></div></Show>
        <label class="svc-check"><input type="checkbox" checked={review()} onChange={e=>setReview(e.currentTarget.checked)}/>Review changes, replies and exports individually</label>
        <div class="cluster"><button class="primary" disabled={p.busy()||!desk()||(!preset()&&!scopes().length)||!name()} onClick={()=>void p.work(()=>cmd("grant",{name:name(),ttl_seconds:ttl(),calls:calls(),preset:preset()||undefined,scopes:preset()?[]:scopes(),review:review()}))}>Grant access</button></div>
        <code class="svc-command">antigem-mock mcp --operator READY_FILE --delegate {name()}</code>
      </Panel>
      <Panel title="Current grants" tools={<button disabled={p.busy()} onClick={()=>void p.work(refresh)}>Refresh grants</button>}>
        <Index each={desk()?.grants} fallback={<div class="svc-empty">No assistant has a named grant.</div>}>{g=>
          <div class="stack svc-grant">
            <div class="cluster"><b>{g().name}</b><small>{g().remaining} calls · {g().seconds}s</small><span class="stretch"/>
              <button disabled={p.busy()} onClick={()=>void p.work(()=>cmd("revoke",{name:g().name}))}>Revoke {g().name}</button></div>
            <Show when={g().preset}><details><summary>Role · {g().preset}</summary><pre>{pretty(g().allowed)}</pre></details></Show>
            <div class="cluster"><For each={g().scopes}>{scope=><span class="tag">{scope}</span>}</For></div>
            <Show when={g().pending}>{pending=><div class="stack">
              <b>Review proposed action</b>
              <p>This is untrusted project data. Check the full change before approving.</p>
              <pre>{pretty(pending().operation)}</pre><code class="break">{pending().digest}</code>
              <button disabled={p.busy()} onClick={()=>void p.work(()=>cmd("approve",{name:g().name,digest:pending().digest}))}>Approve this action once</button>
            </div>}</Show>
            <Show when={g().approved}><small>One reviewed action is ready to retry.</small></Show>
          </div>
        }</Index>
      </Panel>
    </div>
    <ServiceCatalog api={p.api} work={p.work} busy={p.busy}/>
    <Panel title="Operator receipts">
      <Index each={desk()?.receipts.slice(-20).toReversed()} fallback={<p>Activity appears when tools run.</p>}>{entry=>
        <div class="cluster line"><code>#{entry().id}</code><strong>{entry().actor}</strong><span>{entry().action}</span>
          <span class="stretch"/><code>{entry().digest.slice(0,12)}</code><span class="tag">{entry().status}</span></div>
      }</Index>
    </Panel>
  </div>
}
export function LiveQueue(p:Common&{apply:(job:Job,rule:Rule)=>void}){
  const [jobs,setJobs]=createSignal<Job[]>([])
  const [id,setId]=createSignal("")
  const [text,edit]=createSignal("")
  const [review,setReview]=createSignal<{draft:{rule:Rule;test:Dict};review:string}>()
  const current=()=>jobs().find(i=>i.id===id())??jobs()[0]
  let locked=false
  const choose=(job:Job)=>{setId(job.id);edit(job.pending??"");setReview(undefined)}
  async function refresh(){
    if(locked)return
    const prior=current()
    const response=await operation<{items:Job[]}>(p.api,{action:"queue"})
    if(locked)return
    setJobs(response.items)
    const selected=current()
    if(selected&&selected.id!==prior?.id)choose(selected)
    else if(selected&&selected.sent!==prior?.sent)edit(selected.pending??"")
  }
  onMount(()=>void p.work(refresh))
  every(600,()=>void refresh().catch(()=>{}))
  async function act(op:string){
    const row=current()
    if(!row)return
    locked=true
    try{
      const next=await operation<Job>(p.api,{action:"intervene",op,id:row.id,expected:row.revision,...(["suggest","edit"].includes(op)?{text:text()}:{})})
      setJobs(jobs().map(item=>item.id===row.id?next:item))
      edit(next.pending??"")
      p.notice("Reply "+next.state+".")
    }finally{locked=false}
  }
  async function capture(confirm:boolean){
    const job=current()
    if(!job)return
    const result=await operation<{draft:{rule:Rule;test:Dict};review:string;accepted:boolean}>(p.api,
      {action:"capture",id:job.id,expected:job.revision,...(confirm?{reviewed:review()?.review}:{})})
    setReview(result)
    if(result.accepted){
      download("reviewed-reply.json",result.draft)
      p.apply(job,result.draft.rule)
    }
  }
  return <div class="svc-grid">
    <Panel title="Held requests" tools={<span class="tag">{jobs().filter(j=>!j.finished).length} open</span>}>
      <Index each={jobs()} fallback={<p>Activate the Live support template, then call its answer endpoint from your app.</p>}>{job=>
        <button class="svc-item" aria-pressed={current()?.id===job().id} onClick={()=>choose(job())}>
          <b>{job().route}</b><small>{job().state} · {job().frames} chunks</small>
        </button>}</Index>
    </Panel>
    <Panel title="Live reply">
      <Show when={current()} fallback={<div class="svc-empty"><b>Waiting for a request</b><p>Manual replies wait up to 45 seconds. Sent text stays locked.</p></div>}>{row=>
        <div class="stack">
          <div class="cluster"><span class="tag">{row().state}</span><b>{row().actor??"Unclaimed"}</b>
            <span class="stretch"/><small>{row().sent} bytes sent · {Math.ceil(row().remaining_ms/1000)}s left</small></div>
          <Show when={!row().finished}>
            <Show when={row().actor!=="owner"} fallback={<div class="stack">
              <label>Unsent reply<textarea rows={5} value={text()} onInput={e=>edit(e.currentTarget.value)}/></label>
              <Show when={row().suggested}><pre>{row().suggested}</pre><button onClick={()=>void p.work(()=>act("approve"))}>Approve suggestion</button></Show>
              <div class="cluster"><For each={[["edit","Apply edit"],["suggest","Suggest"],["step","Send a chunk"],["resume","Resume"],["pause","Pause reply"],["release","Release"],["reject","Reject"]] as const}>{([key,title])=>
                <button classList={{primary:key==="edit"}} onClick={()=>void p.work(()=>act(key))}>{title}</button>}</For></div>
            </div>}>
              <button class="primary" onClick={()=>void p.work(()=>act(row().actor?"takeover":"claim"))}>{row().actor?"Take over":"Claim reply"}</button>
            </Show>
            <button onClick={()=>void p.work(()=>act("cancel"))}>Cancel reply</button>
          </Show>
          <Show when={row().state==="produced"}>
            <button onClick={()=>void p.work(()=>capture(false))}>Review rule and test</button>
            <Show when={review()}><pre>{pretty(review()?.draft)}</pre><button class="primary" onClick={()=>void p.work(()=>capture(true))}>Download and apply to draft</button></Show>
          </Show>
        </div>
      }</Show>
    </Panel>
  </div>
}
export function Decisions(p:{view:View;load:()=>void}){
  const [selected,choose]=createSignal<History>()
  return <div class="svc-grid">
    <Panel title="Recent decisions" tools={<button onClick={p.load}>Refresh</button>}>
      <For each={p.view.decisions.toReversed()} fallback={<p>No recent served requests. Dry runs do not appear here.</p>}>{row=>
        <button class="svc-item" aria-pressed={selected()===row} onClick={()=>choose(row)}><strong>{row.route}</strong>
          <small>r{row.revision} · {row.status} · {row.bytes} bytes</small></button>
      }</For>
    </Panel>
    <Panel title="Decision inspector"><Show when={selected()??p.view.decisions.at(-1)} fallback={<p>Choose a decision to inspect its branch and delivery.</p>}>{row=><>
      <div class="cluster"><b>{row().route}</b><span class="tag">{row().status}</span><small>{row().media}</small></div>
      <Show when={row().selection}><div class="svc-flow"><span>Request</span><i>→</i><span>{row().selection?.branch??"No match"}</span><i>→</i><span>{row().delivery?.state??"Checked"}</span></div></Show>
      <pre>{pretty(row())}</pre>
    </>}</Show></Panel>
  </div>
}
