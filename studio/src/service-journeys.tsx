import {For,Show,createSignal,onMount,onCleanup} from "solid-js"
import {type Api,every,label,errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import {Icon} from "./icons"
import type {Dict,Task,View} from "./service-types"

type Link={source:string;collection:string;model:string;socket:string;chat:string;project:string;room:string;event:string;fanout:number;fields:string[]}
type Run={run:string;actor:string;tenant:string;status:string;parent?:string;correlation:string;order?:string;total_cents?:number;
  event_id?:string;message?:string;committed:boolean;passed:boolean;revoked:boolean;paused:boolean;fault:string;acknowledged:boolean;
  pending:string[];changes:{collection:string;action:string;id:string;before_version?:number;after_version?:number}[];
  timeline:{id:number;parent?:number;step:string;at_ms:number;adapter:string}[]}
type Status={runs:Run[];disabled:string[];link?:Link}
type Difference={same_input:boolean;same_effects:boolean;changed:string[];first:Dict;second:Dict}
const faults=[["","No fault"],["http","Reject checkout"],["socket","Drop notification"],["chat","Chat unavailable"],["hold","Hold for manual review"]] as const
const order={items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}
type Options={api:Api;view:View;work:Task;issue:(s:string)=>void;starter:()=>void}
export default function Journeys(p:Options){
  const [status,update]=createSignal<Status>()
  const [current,show]=createSignal<Run>()
  const [name,identify]=createSignal("buyer1")
  const [actor,who]=createSignal("ada")
  const [tenant,account]=createSignal("default")
  const [key,pin]=createSignal(1)
  const [chat,model]=createSignal("")
  const [fault,choose]=createSignal("")
  const [paused,pause]=createSignal(false)
  const [message,body]=createSignal(pretty(order))
  const [manual,decide]=createSignal("packed")
  const [target,copy]=createSignal("replay1")
  const [compare,select]=createSignal("")
  const [diff,report]=createSignal<Difference>()
  const [busy,lock]=createSignal(false)
  const [notice,say]=createSignal("")
  const [replay,inject]=createSignal("")
  const [recover,reopen]=createSignal(false)
  const active=()=>status()?.link
  const call=<T,>(op:string,input:Dict={})=>p.api.post<T>("service-journeys",{action:"journey_"+op,...(!["status","compare"].includes(op)?{expected:p.view.revision}:{}),...input})
  let closed=false,polling=false
  async function refresh(){
    if(!p.view.websocket)return
    const next=await call<Status>("status")
    if(closed)return
    update(next)
    const id=current()?.run??next.runs[0]?.run
    if(!id||!next.runs.some(v=>v.run===id))show(undefined)
    else{
      const row=await call<Run>("status",{run:id})
      if(!closed&&(!current()||current()?.run===id)&&JSON.stringify(row)!==JSON.stringify(current()))show(row)
    }
  }
  async function poll(){
    if(polling)return
    polling=true
    try{await refresh()}catch(e){p.issue(errorText(e))}
    finally{polling=false}
  }
  onMount(()=>void poll())
  every(1500,()=>void poll())
  onCleanup(()=>{closed=true})
  function chooseRun(id:string){
    void p.work(async()=>{report(undefined);say("");show(await call<Run>("status",{run:id}))})
  }
  async function begin(){
    const request={project:active()!.project,run:name(),actor:actor(),tenant:tenant(),key_id:key(),chat_key_id:chat()?Number(chat()):undefined,
      fault:fault(),paused:paused(),order:JSON.parse(message())}
    const row=await call<Run>("begin",{request,recover:recover()})
    report(undefined);show(row);say(recover()?"Committed order recovered. Review before resuming.":"Journey ready. No order sent yet.")
    await refresh()
    identify("buyer"+((status()?.runs.length??0)+1))
  }
  async function execute(){
    if(!current()||busy())return
    const run=current()!.run
    lock(true);say("");report(undefined);p.issue("")
    try{
      const result=await call<Run>("execute",{run})
      if(!closed&&current()?.run===run)show(result)
      await refresh()
    }catch(e){p.issue(errorText(e))}finally{lock(false)}
  }
  function control(op:string,values:Dict={}){
    void p.work(async()=>{
      say("");report(undefined)
      const response=await call<Run|Status>("control",{request:{op,...(op==="adapter"?{}:{run:current()!.run}),...values}})
      if("runs" in response)update(response);else show(response)
      await refresh()
    })
  }
  async function fork(){
    const run=current()!.run
    const row=await call<Run>("fork",{run,target:target(),fault:replay()==="inherit"?undefined:replay()})
    select(run);report(undefined);show(row);await refresh();copy("replay"+((status()?.runs.length??0)+1))
    say("Fresh test run created. The source order stays unchanged.")
  }
  return <Show when={active()} fallback={<Panel title="Trace an order across services">
    <p>Connect an order API, WebSocket room and status model in one project. Activate the project before starting a journey.</p>
    <button disabled={!p.view.websocket} onClick={p.starter}>Load order journey</button>
    <Show when={!p.view.websocket}><small>Use a realtime-enabled build.</small></Show>
  </Panel>}>{link=><div class="stack">
    <div class="svc-strip">
      <div><b>{link().project}</b><small>Only {link().fields.join(" and ")} are shared with the status model.</small></div>
      <div class="svc-flow"><span>{link().source} / {link().collection}</span><i>→</i><span>{link().socket} / {link().room}</span><i>→</i><span>{link().model}</span></div>
      <button class="bare" onClick={()=>void poll()}><Icon name="reload"/>Refresh timeline</button>
    </div>
    <Show when={notice()}><p class="svc-notice" role="status">{notice()}</p></Show>
    <div class="client-collections">
      <div class="stack">
        <Panel title="Buyer journey">
          <div class="two">
            <label>Run ID<input value={name()} onInput={e=>identify(e.currentTarget.value)}/></label>
            <label>Buyer<input value={actor()} onInput={e=>who(e.currentTarget.value)}/></label>
          </div>
          <label>Fault<select value={fault()} onChange={e=>choose(e.currentTarget.value)}><For each={faults}>{([id,title])=><option value={id}>{title}</option>}</For></select></label>
          <details class="svc-fold"><summary>Order and identity</summary><div class="stack">
            <label>Order body<textarea class="code-input" rows={7} value={message()} onInput={e=>body(e.currentTarget.value)}/></label>
            <label>Tenant<input value={tenant()} onInput={e=>account(e.currentTarget.value)}/></label>
            <label>Service key ID<input type="number" min={1} value={key()} onInput={e=>pin(e.currentTarget.valueAsNumber)}/></label>
            <label>Optional provider key ID<input type="number" min={1} value={chat()} onInput={e=>model(e.currentTarget.value)}/></label>
            <label class="svc-check"><input type="checkbox" checked={paused()} onChange={e=>pause(e.currentTarget.checked)}/>Start paused</label>
            <label class="svc-check"><input type="checkbox" checked={recover()} onChange={e=>reopen(e.currentTarget.checked)}/>Recover from a saved receipt</label>
          </div></details>
          <button class="primary" disabled={busy()} onClick={()=>void p.work(begin)}><Icon name="plus"/>{recover()?"Recover journey":"Create journey"}</button>
          <For each={status()?.runs}>{r=><button class="svc-item" disabled={busy()} aria-pressed={current()?.run===r.run} onClick={()=>chooseRun(r.run)}>
            <Icon name={r.passed?"check":r.revoked?"lock":"clock"}/><b class="stretch">{r.run}</b><small>{r.passed?"Passed":r.revoked?"Revoked":r.paused?"Paused":r.pending.length+" pending"}</small>
          </button>}</For>
        </Panel>
        <Panel title="Journey adapters">
          <For each={["http","socket","chat"]}>{adapter=>{
            const off=()=>status()?.disabled.includes(adapter)
            return <div class="pair"><b>{adapter.toUpperCase()}</b>
              <button onClick={()=>control("adapter",{adapter,enabled:!!off()})}>{off()?"Enable":"Disable"} {adapter}</button></div>
          }}</For>
          <small>Controls apply only to linked journeys in this project.</small>
        </Panel>
      </div>
      <div class="stack">
        <Panel title="Correlated timeline" tools={<Show when={current()}>{r=><b class="badge" classList={{"svc-bad":!r().passed}}>{r().passed?"Passed":r().revoked?"Revoked":r().paused?"Paused":"Incomplete"}</b>}</Show>}>
          <Show when={current()} fallback={<div class="svc-empty"><Icon name="stream" size={24}/><b>Create a journey to test all three services</b><small>The simulator connects to its own data port. No live model call.</small></div>}>{r=><>
            <div class="cluster"><b>{r().run}</b><span class="tag">{r().tenant} / {r().actor}</span><Show when={r().parent}><small>Forked from {r().parent}</small></Show></div>
            <code>{r().correlation}</code>
            <div class="cluster">
              <button class="primary" onClick={()=>void execute()} disabled={busy()||r().paused||r().revoked||r().passed}><Icon name="play"/>{busy()?"Running…":"Run journey"}</button>
              <button disabled={r().revoked} onClick={()=>control(r().paused?"resume":"pause")}>{r().paused?"Resume journey":"Pause journey"}</button>
              <button class="destructive" disabled={r().revoked} onClick={()=>control("revoke")}>Revoke run</button>
            </div>
            <Show when={r().pending.length}><p class="banner">Outstanding · {r().pending.map(label).join(", ")}</p></Show>
            <Show when={r().fault==="hold"&&r().committed&&!r().revoked}>
              <div class="cluster"><select class="stretch" aria-label="Manual status" value={manual()} onChange={e=>decide(e.currentTarget.value)}>
                <option>packed</option><option>confirmed</option><option>delayed</option>
              </select><button onClick={()=>control("release",{status:manual()})}>Release status</button></div>
            </Show>
            <Show when={!r().paused&&!r().passed&&!r().revoked&&r().fault!=="hold"}>
              <button onClick={()=>control("reconcile")} disabled={busy()}>Clear fault and reconcile</button>
            </Show>
            <Show when={r().committed}>
              <div class="cluster"><span class="badge">Committed</span><b>{r().order}</b><span>{r().total_cents} cents</span>
                <span class="tag">{r().acknowledged?"Acknowledged":"Awaiting delivery"}</span></div>
              <code>{r().event_id}</code>
            </Show>
            <Show when={r().message}><p class="svc-notice">{r().message}</p></Show>
            <div class="client-outcomes"><For each={r().timeline}>{v=>
              <div class="client-record"><div class="cluster"><small>#{v.id}</small><span class="tag">{v.adapter}</span><b>{label(v.step)}</b></div>
                <small>{v.at_ms} ms</small></div>
            }</For></div>
            <Show when={r().changes?.length}><details><summary>Committed changes</summary>
              <For each={r().changes}>{v=><div class="client-record"><code>{v.collection}/{v.id}</code><b>{v.action}</b><small>v{v.before_version??"–"} → v{v.after_version??"–"}</small></div>}</For>
            </details></Show>
          </>}</Show>
        </Panel>
        <Show when={current()}><Panel title="Replay and compare">
          <div class="cluster">
            <label class="stretch">Fork ID<input value={target()} onInput={e=>copy(e.currentTarget.value)}/></label>
            <label class="stretch">Replay fault<select value={replay()} onChange={e=>inject(e.currentTarget.value)}>
              <option value="inherit">Repeat original fault</option><For each={faults}>{([id,title])=><option value={id}>{title}</option>}</For>
            </select></label>
            <button class="client-align" disabled={busy()||current()?.revoked} onClick={()=>void p.work(fork)}>Fork journey</button>
          </div>
          <div class="cluster">
            <select aria-label="Compare journey" class="stretch" value={compare()} onChange={e=>select(e.currentTarget.value)}>
              <option value="">Choose run…</option><For each={status()?.runs.filter(v=>v.run!==current()?.run)}>{r=><option>{r.run}</option>}</For>
            </select>
            <button disabled={!compare()||busy()} onClick={()=>void p.work(async()=>{report(await call<Difference>("compare",{first:compare(),second:current()!.run}))})}>Compare journeys</button>
          </div>
          <Show when={diff()}>{v=><div class="stack">
            <b>{v().same_effects?"Same outcomes":"Changed · "+v().changed.join(", ")}</b>
            <small>{v().same_input?"Same order and buyer":"Different inputs"}</small>
            <div class="two"><pre>{pretty(v().first)}</pre><pre>{pretty(v().second)}</pre></div>
          </div>}</Show>
        </Panel></Show>
      </div>
    </div>
  </div>}</Show>
}
