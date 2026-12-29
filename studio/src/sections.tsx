import {For, Match, Show, Switch, createResource, createSignal, onCleanup, type JSX} from "solid-js"
import {Api, Clock, Ledger, Model, Row, Run, TestKey, Workspace, copy, errorText, every, label, number} from "./api"
import {Icon, type Glyph} from "./icons"
import {Empty, Stats, Badge} from "./requests"

export type Section="Overview"|"Requests"|"Projects"|"Sessions"|"Providers"|"Models"|"Test keys"|"Scenarios"|"Agents"|"Runs"|"Settings"
export const navigation:[Section,Glyph][][]=[
  [["Overview","overview"],["Requests","requests"],["Sessions","sessions"],["Runs","runs"]],
  [["Providers","providers"],["Models","models"],["Test keys","keys"],["Scenarios","scenarios"],["Agents","agents"]],
  [["Projects","project"],["Settings","settings"]]
]
export type Context={api:Api;workspace:Workspace;rows:Row[];total:number;go:(page:Section)=>void;refresh:()=>void}
export function Panel(p:{title:string;tools?:JSX.Element;children:JSX.Element}){
  return <section class="box card"><div class="paneltop"><h2>{p.title}</h2>{p.tools}</div><div class="inset">{p.children}</div></section>
}
export function Copy(p:{text:string}){
  const [notice,set]=createSignal("Copy")
  return <button onClick={()=>void copy(p.text).then(()=>set("Copied"),()=>set("Select manually"))}><Icon name="copy"/>{notice()}</button>
}
export function Secret(p:{text:string;hide:()=>void}){
  const timer=setTimeout(p.hide,60000)
  onCleanup(()=>clearTimeout(timer))
  return <div class="secret"><b>Save this credential now</b><p>Hidden after one minute or when you leave this view.</p>
    <code class="break">{p.text}</code><div class="cluster"><Copy text={p.text}/><button onClick={p.hide}>Hide</button></div>
  </div>
}
function Overview(p:Context){
  return <><Stats rows={p.rows} total={p.total}/>
    <div class="two">
      <Panel title="Local service">
        <div class="cluster"><Icon name="shield"/><b>Offline simulation</b></div>
        <p>Provider requests stay on this machine. Keep any client-side tools isolated.</p>
        <dl><dt>Project</dt><dd>{p.workspace.project.id??"Untitled"}</dd>
          <dt>Catalog revision</dt><dd>{p.workspace.catalog}</dd>
          <dt>Models</dt><dd>{p.workspace.models}</dd>
          <dt>Sessions</dt><dd>{p.workspace.sessions}</dd>
          <dt>Data connections</dt><dd>{p.workspace.active}</dd>
        </dl>
        <Show when={p.workspace.role==="owner"}><code>{p.workspace.service}</code> <Copy text={p.workspace.service}/></Show>
      </Panel>
      <Panel title="Recent requests" tools={<button class="bare" onClick={()=>p.go("Requests")}>See traffic <Icon name="arrow"/></button>}>
        <For each={p.rows.slice(0,6)} fallback={<Empty title="Waiting for traffic"/>}>{r=><div class="line pair"><span>#{r.id} · {r.route}</span><Badge row={r}/></div>}</For>
      </Panel>
    </div></>
}
function Privacy(p:Context){
  const [state,{refetch}]=createResource(()=>p.api.get("captures"))
  const [msg,setMsg]=createSignal("")
  const command=async (action:string)=>{
    try{
      await p.api.post("captures",action==="start"?{action,seconds:300}:{action})
      await refetch()
      setMsg(action==="start"?"Capture enabled for five minutes.":"Capture disabled and samples cleared.")
    }catch(e){setMsg(errorText(e))}
  }
  every(5000,refetch)
  return <Panel title="Synthetic text capture">
    <p>By default only metadata is retained. Enabling capture accepts up to 16 short messages from requests marked <code>x-mock-synthetic: true</code>. Only use invented text.</p>
    <div class="pair"><span>{state()?.enabled?number(state()?.count)+" samples in memory":"Off"}</span>
      <button onClick={()=>void command(state()?.enabled?"clear":"start")}>{state()?.enabled?"Clear samples":"Enable for 5 minutes"}</button></div>
    <small role="status">{msg()}</small>
  </Panel>
}
function ClockControl(p:Context){
  const [ms,setMs]=createSignal(1000)
  const [clock,{refetch}]=createResource(()=>p.api.get("clock"))
  const [notice,set]=createSignal("")
  const command=async (op:string,c:Clock)=>{
    try{
      await p.api.post("clock",{id:"ui-"+crypto.randomUUID(),expected:c.revision,op,ms:op==="advance"?ms:undefined})
      set("Clock updated.")
      p.refresh()
    }catch(e){set(errorText(e))}
    void refetch()
  }
  every(2000,refetch)
  return <Panel title="Provider clock">
    <Show when={clock()}>{c=><>
      <p>{c().paused?"Paused":"Running"} · {number(c().now_ms)} ms · {c().waiting} future waits</p>
      <div class="cluster">
        <button onClick={()=>void command(c().paused?"resume":"pause",c())}>{c().paused?"Resume clock":"Pause clock"}</button>
        <Show when={c().paused}>
          <button onClick={()=>void command("step",c())}>Step</button>
          <button onClick={()=>void command("idle",c())}>Run to idle</button>
          <input class="narrow" type="number" min="0" value={ms()} aria-label="Advance milliseconds" onInput={e=>setMs(e.currentTarget.valueAsNumber)}/>
          <button onClick={()=>void command("advance",c())}>Advance ms</button>
        </Show>
      </div></>}</Show>
    <small role="status">{notice()}</small>
  </Panel>
}
function Viewers(p:Context){
  const [view,{refetch}]=createResource(()=>p.api.get("viewers"))
  const [secret,setSecret]=createSignal("")
  const [error,setError]=createSignal("")
  async function create(){
    try{
      const v=await p.api.post<{viewer:string}>("viewers",{action:"create",seconds:900})
      setSecret(v.viewer)
      void refetch()
    }catch(e){setError(errorText(e))}
  }
  async function revoke(id:number){
    try{
      await p.api.post("viewers",{action:"revoke",id})
      setSecret("")
      void refetch()
    }catch(e){setError(errorText(e))}
  }
  return <Panel title="Read-only viewers">
    <p>Share redacted metadata for 15 minutes. A viewer cannot see captured text or change a running simulation.</p>
    <button onClick={()=>void create()}><Icon name="eye"/>Create viewer key</button>
    <Show when={secret()}><Secret text={secret()} hide={()=>setSecret("")}/></Show>
    <For each={view()?.viewers}>{v=><div class="line pair"><span>Viewer #{v.id}</span><button onClick={()=>void revoke(v.id)}>Revoke</button></div>}</For>
    <small role="status">{error()}</small>
  </Panel>
}
export function Sessions(p:{sessions:Run[]}){
  return <div class="stack"><For each={p.sessions} fallback={<Empty icon="sessions" title="No stateful sessions" body="Start the lost-confirmation example to trace a multi-turn tool exchange."/>}>{r=>
    <div class="run"><div class="pair"><b>{r.run} · {r.actor}</b><span class="badge" classList={{bad:r.indeterminate}}>{r.indeterminate?"Unknown delivery":r.state}</span></div>
      <p>Key #{r.key_id??"detached"} · Turn {r.turn} · Version {r.version} {r.checkpoint?" · checkpoint":""}</p>
      <details><summary>Activity</summary><ol><For each={r.history}>{v=><li>{label(v)}</li>}</For></ol></details>
    </div>
  }</For></div>
}
function Conversations(p:Context&{agents:boolean}){
  const [sessions,{refetch}]=createResource(()=>p.api.get("sessions"))
  const [ledger,{refetch:reload}]=createResource(()=>p.api.get("ledger"))
  every(3500,()=>{void refetch();void reload()})
  return <div class="two"><Panel title={p.agents?"Agent sessions":"Live conversations"}>
    <Sessions sessions={sessions()?.sessions.filter(s=>!p.agents||s.actor!=="main")??[]}/>
  </Panel><Panel title={p.agents?"Child work":"Recent charges"}>
    <For each={ledger()?.ledger.transactions.filter(t=>!p.agents||t.work==="child").slice(-32).toReversed()} fallback={<Empty title="No matching activity"/>}>{t=>
      <div class="line pair"><span>#{t.id} {t.account} · {t.model}</span><b>{t.cost} credits</b></div>
    }</For>
  </Panel></div>
}
function Runs(p:Context){
  const [active,{refetch}]=createResource(()=>p.api.get("generators"))
  const [ledger,{refetch:charges}]=createResource(()=>p.api.get("ledger"))
  const [notice,set]=createSignal("")
  every(1800,()=>{void refetch();void charges()})
  const command=async(id:number,command:string)=>{
    try{await p.api.post("generators",{id,command});void refetch()}
    catch(e){set(errorText(e))}
  }
  return <div class="two">
    <Panel title="Active generators"><small role="status">{notice()}</small>
      <For each={active()} fallback={<Empty title="No active generators" body="Use a loop recipe to watch live generation here."/>}>{g=><div class="line">
        <b>Request #{g.id} · {number(g.progress.bytes)} B</b>
        <div class="cluster">
          <button onClick={()=>void command(g.id,g.paused?"resume":"pause")}>{g.paused?"Resume run":"Pause run"}</button>
          <button class="destructive" onClick={()=>void command(g.id,"cancel")}><Icon name="stop"/>Stop run</button>
        </div>
      </div>}</For>
    </Panel>
    <Panel title="Virtual credits">
      <Show when={ledger()}>{l=><Accounts view={l()}/>}</Show>
    </Panel>
  </div>
}
export function Accounts(p:{view:Ledger}){
  return <For each={Object.entries(p.view.ledger.accounts)} fallback={<Empty icon="keys" title="No metered accounts" body="Attach a test key to an account to see reserved and settled credits."/>}>{([name,w])=>
    <div class="line"><b>{name}</b><dl><dt>Balance</dt><dd>{w.balance??"Unlimited"}</dd><dt>Spent</dt><dd>{w.spent}</dd><dt>Held</dt><dd>{w.held}</dd></dl></div>
  }</For>
}
function Inventory(p:Context&{page:Section}){
  const [catalog]=createResource(()=>p.api.get("catalog"))
  const [keys]=createResource(()=>p.api.get("keys"))
  const [search,set]=createSignal("")
  const models=()=>catalog()?.catalog.models??[]
  const provider=(m:Model)=>m.provider+"/"+m.id
  return <Panel title={p.page+" · catalog r"+p.workspace.catalog}>
    <Switch>
      <Match when={p.page==="Test keys"}>
        <For each={keys()?.keys}>{(k:TestKey)=><div class="line pair"><b>#{k.id} {k.label??"Test key"}</b><span>{k.provider??"All providers"} · {k.scopes?.join(", ")??"All scopes"}</span></div>}</For>
      </Match>
      <Match when={p.page==="Providers"}>
        <For each={["openai","anthropic","gemini"]}>{name=>{
          const url=p.workspace.service+"/"+name+(name==="gemini"?"/v1beta":"/v1")
          return <div class="line pair"><div><b>{name}</b> · {models().filter(m=>m.provider===name).length} models<p><code>{url}</code></p></div><Copy text={url}/></div>
        }}</For>
      </Match>
      <Match when={p.page==="Models"}>
        <input aria-label="Search models" placeholder="Search by provider or model" type="search" value={search()} onInput={e=>set(e.currentTarget.value)}/>
        <For each={models().filter(m=>provider(m).includes(search())).slice(0,100)}>{m=><div class="line pair"><b>{provider(m)}</b><span>{number(m.context)} context · {m.stream?"Streaming":"JSON"}</span></div>}</For>
      </Match>
    </Switch>
  </Panel>
}
function Project(p:Context&{page:Section}){
  const [faults]=createResource(()=>p.api.get("faults"))
  return <div class="two">
    <Panel title="Current project"><div class="cluster"><Icon name="box"/><b>{p.workspace.project.id??"No active scenario"}</b><span class="tag">Revision {p.workspace.project.revision}</span></div>
      <p>Each service instance runs a single active scenario and catalog.</p>
      <button onClick={()=>p.go("Requests")}>View traffic <Icon name="arrow"/></button>
    </Panel>
    <Panel title="Active fault policy">
      <For each={faults()?.policy?.rules} fallback={<p>No campaign enabled.</p>}>{f=><div class="line pair"><b>{f.id}</b><span>{label(f.kind)} · priority {f.priority}</span></div>}</For>
      <For each={faults()?.history?.slice(-10).toReversed()}>{f=><p>Key #{f.key_id} · {label(f.decision.kind)} · {number(f.time_ms)} ms</p>}</For>
    </Panel>
  </div>
}
export function Sections(p:Context&{page:Section}){
  return <div class="stack section-page"><div class="titlebar"><h1>{p.page}</h1></div>
    <Switch>
      <Match when={p.page==="Overview"}><Overview {...p}/></Match>
      <Match when={p.page==="Settings"}><div class="two"><Privacy {...p}/><ClockControl {...p}/><Viewers {...p}/></div></Match>
      <Match when={p.page==="Sessions"||p.page==="Agents"}><Conversations {...p} agents={p.page==="Agents"}/></Match>
      <Match when={p.page==="Runs"}><Runs {...p}/></Match>
      <Match when={p.page==="Projects"||p.page==="Scenarios"}><Project {...p}/></Match>
      <Match when={["Providers","Models","Test keys"].includes(p.page)}><Inventory {...p}/></Match>
    </Switch>
  </div>
}
