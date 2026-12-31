import {For,Index,Show,createSignal,onMount} from "solid-js"
import {type Api,type Clock,label,errorText,every} from "./api"
import {Icon} from "./icons"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Dict,Task,View} from "./service-types"

type Job={id:string;kind:string;state:string;reason:string;terminal:boolean;due:number;deadline:number;effects:number;completed:number;
  attempts:number;repetitions:number;skipped:number;delivery?:{subscription:string;target:string;id:string;attempt:number;transport?:number}}
type Status={jobs:Job[];version:number;drained:boolean;now:number;clock:Clock;history:{sequence:number;at:number;id:string;state:string;reason:string}[];
  subscriptions:{id:string;target:string;active:boolean;event:string}[];incoming:Dict;warning?:string}
type Preview={review:string;preview:Dict;profile:Dict;version:number;job:Job}
type Props={api:Api;view:View;work:Task;say:(v:string)=>void;issue:(v:string)=>void;busy:boolean;starter:()=>void}
const timing=[["delay_ms","Start delay (ms)",1000],["duration_ms","Duration (ms)",500],["attempts","Attempts",3],
  ["backoff_ms","Retry delay (ms)",250],["fail_first","Fail first",0],["deadline_ms","Deadline (ms)",60000],
  ["repetitions","Occurrences",1],["every_ms","Interval (ms)",0]] as const

export default function Scheduler(p:Props){
  const sources=()=>p.view.active?.services.filter(v=>v.scheduler)??[]
  const [id,source]=createSignal(sources()[0]?.id??"")
  const profile=()=>sources().find(s=>s.id===id())?.scheduler
  const [run,target]=createSignal("main")
  const [data,display]=createSignal<Status>()
  const [name,key]=createSignal("invoice1")
  const [kind,type]=createSignal("invoice")
  const [depends,require]=createSignal("")
  const [options,settings]=createSignal<Record<string,number>>(Object.fromEntries(timing.map(([k,,v])=>[k,v])))
  const [ms,advance]=createSignal(1000)
  const [selected,select]=createSignal("")
  const [filter,show]=createSignal("")
  const [labelId,rename]=createSignal("billing")
  const [topic,event]=createSignal("order_created")
  const [peer,receiver]=createSignal("sink")
  const [until,expiry]=createSignal(60000)
  const [grant,authorize]=createSignal(1)
  const [preview,review]=createSignal<Preview>()
  const [history,replay]=createSignal<Dict>()
  const [decision,settle]=createSignal("acknowledged")
  const [confirmation,confirm]=createSignal<Dict>()
  const current=()=>data()?.jobs.find(j=>j.id===selected())
  const scope=()=>({service:id(),tenant:profile()?.tenant,run:run()})
  const call=<T,>(op:string,params:Dict={})=>p.api.post<T>("service-jobs",{action:"job_"+op,...params})
  let serial=0,loading=false
  function reset(){
    serial++;display(undefined);select("");review(undefined);replay(undefined);confirm(undefined)
  }
  async function load(){
    if(!profile()||!run())return
    const n=++serial
    const v=await call<Status>("status",{scope:scope()})
    if(n!==serial)return
    if(data()?.version!==v.version){review(undefined);confirm(undefined)}
    display(v)
  }
  onMount(()=>void load().catch(e=>p.issue(errorText(e))))
  every(1400,()=>{
    if(!p.busy&&!loading&&data()){
      loading=true;void load().catch(e=>p.issue(errorText(e))).finally(()=>loading=false)
    }
  })
  function command(task:Dict){
    void p.work(async()=>{
      serial++
      await call("command",{scope:scope(),version:data()?.version,expected:p.view.revision,task})
      confirm(undefined);replay(undefined);review(undefined);await load()
      if(task.id)select(String(task.id))
      p.say("Applied "+label(String(task.op))+".")
    })
  }
  function queue(){
    command({op:"enqueue",kind:kind(),id:name(),timing:options(),depends:depends().split(",").map(s=>s.trim()).filter(Boolean)})
  }
  function clock(op:string){
    void p.work(async()=>{
      await call("clock",{change:{id:"clock-"+crypto.randomUUID(),expected:data()!.clock.revision,op,ms:op==="advance"?ms():undefined}})
      await load()
    })
  }
  function deliver(){
    void p.work(async()=>{
      const request={scope:scope(),id:selected(),expected:p.view.revision,version:data()?.version,grant:grant()}
      if(preview()){
        await call("delivery",{...request,reviewed:preview()!.review})
        review(undefined);await load();p.say("Delivery reserved. Check the receipt before retrying.")
      }else review(await call<Preview>("delivery",request))
    })
  }
  function choose(job:Job){
    select(job.id);review(undefined);replay(undefined);confirm(undefined)
  }
  return <Show when={profile()} fallback={<Panel title="Run scheduled work">
    <p>Activate the Scheduled shop template to test recurring jobs, file processing, checkout receipts and webhooks.</p>
    <button class="primary" onClick={p.starter}>Load scheduled shop</button>
  </Panel>}>
    <div class="stack">
      <div class="svc-strip">
        <div class="cluster">
          <label>Service<select value={id()} onChange={e=>{source(e.currentTarget.value);reset();void p.work(load)}}>
            <For each={sources()}>{s=><option>{s.id}</option>}</For></select></label>
          <label>Job run<input value={run()} onInput={e=>{target(e.currentTarget.value);reset()}}/></label>
          <button class="client-align" onClick={()=>void p.work(load)}><Icon name="reload"/>Load jobs</button>
        </div>
        <Show when={data()}>{v=><div class="cluster">
          <b class="tag">{v().clock.paused?"Clock paused":"Clock running"}</b>
          <button onClick={()=>clock(v().clock.paused?"resume":"pause")}>{v().clock.paused?"Resume clock":"Pause clock"}</button>
          <Show when={v().clock.paused}><input type="number" class="narrow" aria-label="Advance by milliseconds" value={ms()} onInput={e=>advance(e.currentTarget.valueAsNumber)}/>
            <button onClick={()=>clock("advance")}>Advance time</button></Show>
        </div>}</Show>
      </div>
      <small>The simulation clock is shared by all services. Target grants expire in real time.</small>
      <Show when={data()?.warning}><p class="warning">{label(data()!.warning!)}</p></Show>
      <Show when={data()}><div class="client-collections">
        <div class="stack">
          <Panel title="Schedule a job" tools={<span class="tag">Synthetic</span>}>
            <div class="two"><label>Job ID<input value={name()} onInput={e=>key(e.currentTarget.value)}/></label>
              <label>Job kind<input value={kind()} onInput={e=>type(e.currentTarget.value)}/></label></div>
            <label>Dependencies<input value={depends()} placeholder="Other job IDs, comma-separated" onInput={e=>require(e.currentTarget.value)}/></label>
            <div class="two"><For each={timing}>{([k,title])=><label>{title}<input type="number" min="0" value={options()[k]} onInput={e=>settings({...options(),[k]:e.currentTarget.valueAsNumber})}/></label>}</For></div>
            <button class="primary" disabled={p.busy||data()?.drained} onClick={queue}><Icon name="plus"/>Schedule job</button>
          </Panel>
          <Panel title="Local callbacks">
            <small>Delivery requires a separate approved loopback write target in API Client.</small>
            <label>Subscription name<input value={labelId()} onInput={e=>rename(e.currentTarget.value)}/></label>
            <label>Committed event<select value={topic()} onChange={e=>event(e.currentTarget.value)}><For each={Object.keys(profile()?.events??{})}>{v=><option>{v}</option>}</For></select></label>
            <div class="two"><label>Target profile<input value={peer()} onInput={e=>receiver(e.currentTarget.value)}/></label>
              <label>Lifetime (ms)<input type="number" value={until()} onInput={e=>expiry(e.currentTarget.valueAsNumber)}/></label></div>
            <button disabled={data()?.drained} onClick={()=>command({op:"subscribe",id:labelId(),target:peer(),event:topic(),ttl_ms:until()})}>Subscribe</button>
            <For each={data()?.subscriptions}>{s=><div class="client-record">
              <code>{s.id} → {s.target}</code><Show when={s.active} fallback={<small>Inactive</small>}>
                <button onClick={()=>command({op:"unsubscribe",id:s.id})}>Unsubscribe {s.id}</button></Show>
            </div>}</For>
            <details><summary>Inbound progress</summary><pre>{pretty(data()?.incoming)}</pre></details>
          </Panel>
        </div>
        <div class="stack">
          <Panel title="Durable jobs" tools={<span class="tag">Queue v{data()?.version}</span>}>
            <div class="cluster"><select aria-label="Filter jobs" class="stretch" value={filter()} onChange={e=>show(e.currentTarget.value)}>
              <option value="">All states</option><For each={["pending","running","retry_wait","dead_letter","quarantine","ready","delivering","complete","cancelled","compensated"]}>{v=><option value={v}>{label(v)}</option>}</For>
            </select><button class={data()?.drained?"":"destructive"} onClick={()=>data()?.drained?command({op:"resume"}):confirm({op:"drain"})}>{data()?.drained?"Resume queue":"Drain queue"}</button></div>
            <Show when={confirmation()}>{task=><div class="stack warning">
              <b>Confirm {label(String(task().op))} for {String(task().id??"all unfinished jobs in "+run())}</b>
              <p>Check the application state and delivery receipts before continuing.</p>
              <div class="cluster"><button onClick={()=>command(task())}>Confirm job action</button><button onClick={()=>confirm(undefined)}>Go back</button></div>
            </div>}</Show>
            <div class="client-outcomes">
              <Index each={data()?.jobs.filter(j=>!filter()||j.state===filter())} fallback={<div class="svc-empty"><b>No matching jobs</b><small>Schedule work or complete a shop checkout.</small></div>}>{j=>
                <button class="svc-item" aria-pressed={j().id===selected()} onClick={()=>choose(j())}>
                  <Icon name={j().state==="complete"?"check":j().terminal?"alert":"clock"}/>
                  <span class="stretch"><b>{j().id}</b><small>{j().kind} · {j().attempts} {j().attempts===1?"attempt":"attempts"}</small></span>
                  <span class="badge" classList={{"svc-bad":["quarantine","dead_letter"].includes(j().state)}}>{label(j().state)}</span>
                </button>
              }</Index>
            </div>
          </Panel>
          <Show when={current()}>{job=><Panel title="Progress and recovery">
            <div class="cluster"><b>{job().id}</b><span class="tag">{label(job().state)}</span><small>{label(job().reason)}</small></div>
            <dl><dt>Completed</dt><dd>{job().completed} of {job().repetitions} · {job().skipped} skipped</dd>
              <dt>Next due</dt><dd>{job().terminal?"—":Math.max(0,job().due-data()!.now)+" ms"}</dd>
              <dt>Effects</dt><dd>{job().effects}</dd></dl>
            <div class="cluster">
              <button onClick={()=>void p.work(async()=>{replay(await call<Dict>("replay",{id:job().id,scope:scope()}))})}>Replay locally</button>
              <Show when={!job().terminal}><button class="destructive" onClick={()=>command({op:"cancel",id:job().id})}>Cancel job</button></Show>
              <Show when={job().state==="dead_letter"}><button onClick={()=>command({op:"retry",id:job().id})}>Retry job</button></Show>
              <Show when={job().state==="complete"&&!job().delivery}><button onClick={()=>confirm({op:"compensate",id:job().id})}>Compensate</button></Show>
              <Show when={job().terminal&&job().state!=="quarantine"}><button class="destructive" onClick={()=>confirm({op:"prune",id:job().id})}>Remove job</button></Show>
            </div>
            <Show when={job().state==="quarantine"}>
              <p class="warning">Outcome uncertain. Inspect the receiver before retrying.</p>
              <select aria-label="Reconciliation outcome" value={decision()} onChange={e=>settle(e.currentTarget.value)}>
                <option value="acknowledged">Verified acknowledgment</option><option value="not_delivered">Verified no effect</option><option value="abandon">Abandon</option></select>
              <button onClick={()=>confirm({op:"reconcile",id:job().id,outcome:decision()})}>Reconcile job</button>
            </Show>
            <Show when={job().delivery}>{v=><>
              <code>{v().target} · {v().id}</code>
              <Show when={job().state==="ready"}><label>Target grant ID<input type="number" min={1} value={grant()} onInput={e=>{authorize(e.currentTarget.valueAsNumber);review(undefined)}}/></label>
                <Show when={preview()}><pre>{pretty(preview()?.preview)}</pre></Show>
                <button class="primary" onClick={deliver}>{preview()?"Send callback":"Review delivery"}</button></Show>
            </>}</Show>
            <Show when={history()}><small>Local replay sends nothing.</small><pre>{pretty(history())}</pre></Show>
            <div class="client-outcomes"><For each={data()?.history.filter(v=>v.id===job().id).toReversed()}>{row=>
              <div class="client-record"><small>#{row.sequence}</small><b>{label(row.state)}</b><small>{label(row.reason)}</small></div>
            }</For></div>
          </Panel>}</Show>
        </div>
      </div></Show>
    </div>
  </Show>
}
