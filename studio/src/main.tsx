import {createMemo, createSignal, For, onCleanup, Show} from "solid-js"
import {render} from "solid-js/web"
import "./style.css"

type Candidate = {id:string, result:string, failed_field?:string}
type RecordView = {
  id:number; status:number; route?:string; revision?:number; key_id?:number
  method?:string; request_bytes?:number; normalize_us?:number
  delivery?:string; frames?:number; elapsed_ms?:number; omitted?:string
  progress?:{bytes:number;items:number;wire_body_bytes:number;steps:number;approx_tokens:number;sha256:string;complete:boolean}
  fields?:{stream:boolean; message_count:number; tools:number}
  issue?:{code:string; path?:string}
  decision?:{winner?:string; reason?:string; candidates:Candidate[]; slot?:number; draw?:{chosen:string;ordinal:number;algorithm:string;source:string;delay_ms:number}}
}
type Snapshot = {records:RecordView[]; capacity:number; evicted:number}

function Gem(){
  return <svg aria-hidden="true" width="34" height="34" viewBox="0 0 36 36">
    <path fill="#6563ff" d="M2 12 10 3H26L34 12 18 34Z"/>
    <path fill="#969bff" d="M2 12 10 3 13 12 18 34Z"/>
    <path fill="#4342ce" d="M23 12 26 3 34 12 18 34Z"/>
    <path fill="#d0d3ff" d="M10 3H26L23 12H13Z"/>
    <path fill="#ffffff" d="M18 5 19.5 10.5 25 12 19.5 13.5 18 19 16.5 13.5 11 12 16.5 10.5Z"/>
  </svg>
}

const status = (r:RecordView) => r.delivery ?? (r.status >= 400 ? "rejected" : r.omitted ? "omitted" : "inspected")
const failed = (r:RecordView) => r.status >= 400 || ["interrupted","canceled","rejected","failed","incomplete","faulted"].includes(status(r))
const mode = (r:RecordView) => r.fields?.stream ? "Stream" : "JSON"
const duration = (r:RecordView) => r.elapsed_ms !== undefined ? r.elapsed_ms+" ms" : r.normalize_us !== undefined ? r.normalize_us+" µs" : "—"
const path = (r:RecordView) => r.route === "openai.chat" ? "/v1/chat/completions" : r.route === "openai.inspect" ? "/v1/inspect" : r.route ?? "—"
const num = (n?:number) => n?.toLocaleString("en-US") ?? "—"

function Details(p:{r:RecordView}) {
  return <section class="panel detail" aria-label="Request details">
    <div class="paneltop"><h2>Request #{p.r.id}</h2>
      <span class="badge" classList={{bad:failed(p.r)}}>{status(p.r)}</span>
    </div>
    <div class="block">
      <code>{p.r.method} {path(p.r)}</code>
      <dl>
        <dt>HTTP status</dt><dd>{p.r.status ?? "—"}</dd>
        <dt>Delivery</dt><dd>{mode(p.r)}</dd>
        <dt>Request size</dt><dd>{num(p.r.request_bytes)} B</dd>
        <dt>Messages</dt><dd>{num(p.r.fields?.message_count)}</dd>
        <dt>Test key</dt><dd>#{p.r.key_id ?? "—"}</dd>
        <dt>Catalog revision</dt><dd>{p.r.revision ?? "—"}</dd>
        <Show when={p.r.fields?.stream}><dt>Stream records</dt><dd>{num(p.r.frames)}</dd></Show>
        <dt>Elapsed</dt><dd>{duration(p.r)}</dd>
      </dl>
    </div>
    <div class="block">
      <Show when={p.r.progress}>{g=><>
        <h3>Generated output</h3>
        <dl>
          <dt>Decoded bytes</dt><dd>{num(g().bytes)}</dd>
          <dt>Wire body bytes</dt><dd>{num(g().wire_body_bytes)}</dd>
          <dt>Loop steps</dt><dd>{num(g().steps)}</dd>
          <dt>Estimated tokens</dt><dd>{num(g().approx_tokens)}</dd>
        </dl>
        <p>{g().complete ? "Final SHA-256" : "Prefix SHA-256"}</p>
        <code>{g().sha256}</code>
      </>}</Show>
      <h3>Rule evaluation</h3>
      <Show when={p.r.issue}><p class="warning">{p.r.issue?.code} {p.r.issue?.path}</p></Show>
      <Show when={p.r.decision} fallback={<p>No rule evaluated.</p>}>
        <p>{p.r.decision?.reason || "Matched " + p.r.decision?.winner}
          {p.r.decision?.slot != null && " · Slot " + p.r.decision?.slot}</p>
        <Show when={p.r.decision?.draw}>{d=><dl>
          <dt>Outcome</dt><dd>{d().chosen}</dd>
          <dt>Selection</dt><dd>{d().source} · #{d().ordinal}</dd>
          <dt>Added delay</dt><dd>{d().delay_ms} ms</dd>
        </dl>}</Show>
        <ul><For each={p.r.decision?.candidates}>{c=>
          <li><strong>{c.id}</strong><span>{c.failed_field || c.result}</span></li>
        }</For></ul>
      </Show>
    </div>
  </section>
}

function App(){
  const [live,setLive] = createSignal(false)
  const [paused,setPaused] = createSignal(false)
  const [busy,setBusy] = createSignal(false)
  const [warning,setWarning] = createSignal("")
  const [snapshot,setSnapshot] = createSignal<Snapshot>({records:[],capacity:64,evicted:0})
  const [selected,setSelected] = createSignal<number>()
  const [filter,setFilter] = createSignal("All")
  const rows = createMemo(()=>snapshot().records.toReversed())
  const visible = createMemo(()=>rows().filter(r=>filter()==="All" || (filter()==="Errors" ? failed(r) : r.fields?.stream)))
  const active = createMemo(()=>visible().find(r=>r.id===selected()) ?? visible()[0])
  let timer = 0
  let generation = 0
  let token = ""
  let inflight:AbortController|undefined
  let keyField!:HTMLInputElement
  let picker!:HTMLInputElement

  function stop(){
    generation++
    clearTimeout(timer)
    inflight?.abort()
    setBusy(false)
  }
  function lock(){
    stop()
    token=""
    setSelected(undefined)
    setSnapshot({records:[],capacity:64,evicted:0})
    setLive(false)
    setPaused(false)
    setWarning("")
  }
  async function refresh(){
    const current = generation
    setBusy(true)
    const request = new AbortController()
    inflight = request
    const timeout=window.setTimeout(()=>request.abort(),5000)
    try{
      const res=await fetch("/control/v1/requests",{
        headers: {Authorization:"Bearer "+token}, cache:"no-store", redirect:"error",
        credentials:"omit",signal:request.signal
      })
      if (current!==generation) return
      if (res.status===401 || res.status===403){
        lock()
        setWarning("Owner key rejected. Choose the current instance’s credential file.")
        return
      }
      if (!res.ok) throw new Error()
      const next:Snapshot = await res.json()
      if(current!==generation)return
      if(JSON.stringify(next)!==JSON.stringify(snapshot())) setSnapshot(next)
      setWarning("")
      setLive(true)
    }catch{
      if(current===generation)setWarning("The control service is unavailable. Check the server and try again.")
    }finally{
      window.clearTimeout(timeout)
      if(current===generation){
        setBusy(false)
        if(live()&&!paused())timer=window.setTimeout(refresh,1250)
      }
    }
  }
  function connect(value:string){
    stop()
    keyField.value=""
    token=value.trim()
    if(!/^mock-owner-[a-f0-9]{48}$/.test(token)){token="";setWarning("Use an owner key from the running server.");return}
    void refresh()
  }
  async function fromFile(){
    const file=picker.files?.[0]
    picker.value=""
    if(!file)return
    const version=generation
    try{
      if(file.size>4096)throw new Error()
      const {owner}=JSON.parse(await file.text())
      if(typeof owner!=="string")throw new Error()
      if(version===generation)connect(owner)
    }catch{setWarning("Choose the small JSON credential file created at startup.")}
  }
  function toggle(){
    stop()
    setPaused(!paused())
    if(!paused())void refresh()
  }
  onCleanup(stop)
  return <>
    <header><div class="wrap brand"><Gem/><b>AntiGem <span>API Mock</span></b>
      <div class="spacer"/>
      <span class="host">{location.host}</span>
      <Show when={live()}><button class="plain" onClick={lock}>Lock</button></Show>
    </div></header>
    <main class="wrap">
      <Show when={live()} fallback={
        <section class="panel login">
          <span class="eyebrow"><i/> Local service</span>
          <h1>Request inspector</h1>
          <p>Open the credential file shown at startup to inspect request timing, rule matches and stream status.</p>
          <input type="file" hidden ref={picker} accept=".json" onChange={fromFile}/>
          <button class="primary" disabled={busy()} onClick={()=>picker.click()}>Choose credential file</button>
          <div class="separator">or use the owner key</div>
          <form onSubmit={e=>{e.preventDefault();connect(keyField.value)}}>
            <input ref={keyField} type="password" aria-label="Owner key" autocomplete="off" placeholder="Owner key" required/>
            <button disabled={busy()}>Connect</button>
          </form>
          <Show when={warning()}><p role="alert" class="warning">{warning()}</p></Show>
          <small>The file stays in this browser. Only the owner key goes to the local control service.</small>
        </section>
      }>
        <section class="heading"><div><h1>Request inspector</h1><p>Local activity · Last {snapshot().capacity} requests</p></div>
          <div class="tools"><span aria-live="polite" class="live" classList={{off:paused()||!!warning()}}><i/>{paused()?"Paused":warning()?"Offline":"Live"}</span>
          <button onClick={toggle}>{paused()?"Resume":"Pause"}</button></div>
        </section>
        <Show when={warning()}><p role="alert" class="warning">{warning()}</p></Show>
        <section class="panel stats">
          <div><label>Requests</label><strong>{num(snapshot().evicted+rows().length)}</strong></div>
          <div><label>Streams in view</label><strong>{rows().filter(r=>r.fields?.stream).length}</strong></div>
          <div><label>Errors in view</label><strong>{rows().filter(failed).length}</strong></div>
          <div class="chart"><label>Recent outcomes</label><div class="bars" aria-label="Recent outcomes, newest on right">
            <For each={Array.from({length:32},(_,i)=>rows()[31-i])}>{r=>
              <span classList={{ok:!!r&&!failed(r),err:!!r&&failed(r)}} title={r?"#"+r.id+" · "+status(r):""}/>
            }</For>
          </div></div>
        </section>
        <div class="grid">
          <section class="panel history">
            <div class="paneltop"><h2>Traffic</h2>
              <div class="filters"><For each={["All","Streams","Errors"]}>{v=>
                <button aria-pressed={filter()===v} onClick={()=>{setSelected(undefined);setFilter(v)}}>{v}</button>
              }</For></div>
            </div>
            <div class="row columns"><span>ID</span><span>Endpoint</span><span>Result</span><span>Time</span></div>
            <div class="list"><For each={visible()} fallback={<div class="empty">{rows().length?"No requests match this filter.":"Send a chat or inspection request to the data port to begin."}</div>}>{r=>
              <button class="row item" aria-pressed={active()?.id===r.id} onClick={()=>setSelected(r.id)}>
                <span>#{r.id}</span><span><code>{path(r)}</code><small>{mode(r)} · {r.decision?.winner ?? r.issue?.code ?? status(r)}</small></span>
                <span class="badge" classList={{bad:failed(r)}}>{status(r)}</span><span>{duration(r)}</span>
              </button>
            }</For></div>
          </section>
          <Show when={active()} fallback={<aside class="panel empty">Select a request to inspect its details.</aside>}>{r=><Details r={r()}/>}</Show>
        </div>
        <footer>Metadata only · Prompt text, tool arguments and keys are excluded.</footer>
      </Show>
    </main>
  </>
}

render(()=><App/>,document.getElementById("app")!)
