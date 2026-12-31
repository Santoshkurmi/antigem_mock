import {For,Show,Switch,Match,createMemo,createSignal,onMount,onCleanup,lazy,Suspense} from "solid-js"
import {type Context,Panel} from "./sections"
import {Failure,errorText,every,number,label} from "./api"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {type View,type Dict,type Review} from "./service-types"
import {Address,RequestFields,blank,presets,resolveDraft,type Draft} from "./client-request"
import {Response,Console,ms,type Book,type Channel,type Transfer,type Comparison} from "./client-result"
import "./services.css"
import "./client.css"
import {protocols,ProtocolClient} from "./protocols"

const Suites=lazy(()=>import("./service-suites"))
const Targets=lazy(()=>import("./client-targets"))
const Collections=lazy(()=>import("./collections"))
export default function Client(p:Context){
  const [protocol,use]=createSignal("")
  const [suite,suites]=createSignal(false)
  const [target,targets]=createSignal(false)
  const [collection,collections]=createSignal(false)
  const [book,history]=createSignal<Book>()
  const [project,service]=createSignal<View>()
  const [generated,setRoutes]=createSignal<Review["generated_routes"]>()
  const [http,edit]=createSignal(blank())
  const [socket,choose]=createSignal(false)
  const [upgrade,configure]=createSignal(blank(true))
  const [preview,wire]=createSignal<Dict>()
  const [response,show]=createSignal<Transfer>()
  const [pending,wait]=createSignal<Transfer>()
  const [channel,select]=createSignal<Channel>()
  const [issue,say]=createSignal("")
  const [notice,announce]=createSignal("")
  const [first,pin]=createSignal<number>()
  const [comparison,report]=createSignal<Comparison>()
  const [busy,lock]=createSignal(false)
  const draft=()=>socket()?upgrade():http()
  const options=createMemo(()=>presets(project()?.active?.services??[],socket(),generated()))
  const peerLimited=()=>book()?.peer&&!book()?.peer_capture&&draft().url.startsWith((socket()?"ws":"http")+"://127.0.0.1:"+book()?.peer+"/")
  const connected=()=>["open","connecting"].includes(channel()?.state??"")
  let polling=false,closed=false
  function set(update:Partial<Draft>){
    if(socket())configure({...upgrade(),...update})
    else {edit({...http(),...update});if(peerLimited())edit({...http(),keep:false})}
    wire(undefined);say("")
  }
  function mode(ws:boolean){use("");suites(false);targets(false);collections(false);choose(ws);wire(undefined);say("")}
  const fields={get draft(){return draft()},get socket(){return socket()},set,issue:say}
  const call=<T,>(action:string,args:Dict={})=>p.api.post<T>("service-client",{action:"client_"+action,...args})
  const refresh=async()=>history(await call<Book>("history"))
  function error(e:unknown){
    say(e instanceof Failure?errorText(e):e instanceof SyntaxError?"Check the JSON syntax or use a raw body.":e instanceof Error?e.message:"Request failed.")
  }
  async function run(fn:()=>Promise<void>){
    if(busy())return
    lock(true);say("")
    try{await fn()}catch(e){error(e)}finally{lock(false)}
  }
  onMount(()=>{
    if(!p.workspace.services)return
    void run(async()=>{
      await refresh()
      const live=await p.api.read<View>("services")
      const profiles=live.active?.services??[]
      if(profiles.some(v=>v.database)){
        const routes=await p.api.post<Review>("services",{action:"preview",project:live.active,expected:live.revision})
        setRoutes(routes.generated_routes)
      }
      service(live)
      const requested=String(p.api.drafts.get("client-protocol")??"")
      p.api.drafts.delete("client-protocol")
      if(protocols[requested]&&live.active?.services.some(v=>v.kind===requested))use(requested)
      if(!protocol()&&p.api.drafts.has("suite-offer-"+live.active?.id))suites(true)
      const sample=presets(profiles,false,generated())[0]
      const ws=presets(profiles,true)[0]
      if(sample)edit(sample)
      if(ws){configure(ws);if(!sample)choose(true)}
    })
  })
  onCleanup(()=>{
    closed=true
    if(connected())void call("ws_close",{id:channel()!.id}).catch(()=>{})
    if(pending())void call("cancel",{id:pending()!.id}).catch(()=>{})
  })
  async function poll(){
    if(polling||closed||busy())return
    polling=true
    try{
      const job=pending()
      if(job){
        const next=await call<Transfer>("result",{id:job.id})
        if(pending()?.id===job.id){
          if(next.state==="pending")wait(next)
          else{wait(undefined);show(next);await refresh()}
        }
      }
      const ws=channel()
      if(ws&&connected()){
        const next=await call<Channel>("ws_state",{id:ws.id})
        if(channel()?.id===ws.id&&(next.state!==ws.state||next.paused!==ws.paused||next.total!==ws.total))select(next)
      }
    }catch(e){
      if(e instanceof Failure&&e.status===404){wait(undefined);select(undefined)}
      error(e)
    }finally{polling=false}
  }
  every(180,()=>void poll())
  function inspect(){
    void run(async()=>{wire(await call<Dict>(socket()?"ws_preview":"preview",resolveDraft(draft(),socket())))})
  }
  function submit(){
    void run(async()=>{
      const ws=socket()
      const spec=resolveDraft(draft(),ws)
      wire(undefined);announce("")
      if(ws){
        const result=await call<Channel>("ws_open",spec)
        select({...result,messages:[]})
      }else{
        const job=await call<Transfer>("send",spec)
        wait(job);show(undefined);report(undefined)
      }
    })
  }
  function stop(id:number){
    void run(async()=>{
      const job=await call<Transfer>("cancel",{id})
      if(pending()?.id===id){wait(undefined);show(job)}
      await refresh()
    })
  }
  function wsAction(op:string,args:Dict={}){
    void run(async()=>{
      const id=channel()!.id
      if(op==="assert"){
        if(typeof args.equals==="string")args.equals=JSON.parse(args.equals)
        const v=await call<{passed:boolean;message_id:number}>("ws_assert",{...args,id})
        announce(v.passed?"Passed · received message #"+v.message_id:"Failed · no retained incoming message matched.")
      }else if(op==="reconnect"){
        const result=await call<Channel>("ws_reconnect",{...args,id})
        select({...result,messages:[]});announce("");wire(undefined)
      }else await call("ws_"+op,{...args,id})
    })
  }
  function clear(){
    void run(async()=>{
      await call("clear")
      wait(undefined);show(undefined);select(undefined);report(undefined);pin(undefined);wire(undefined);announce("")
      edit(blank());configure(blank(true))
      await refresh()
    })
  }
  return <div class="svc client stack">
    <Show when={p.workspace.services} fallback={<Panel title="Start a local test project">
      <p>Open Studio with services enabled to send synthetic requests and inspect WebSocket messages.</p><code class="svc-command">antigem-mock ui --services</code>
    </Panel>}>
      <div class="svc-strip">
        <div class="cluster"><div class="svc-emblem"><Icon name="terminal" size={23}/></div>
          <div><b>{project()?.active?.id??"Local simulator"}</b><small>{book()?.local}{book()?.peer?" · Peer on "+book()!.peer:""}</small></div></div>
        <div class="svc-switch"><button aria-pressed={!protocol()&&!suite()&&!target()&&!collection()&&!socket()} onClick={()=>mode(false)}><Icon name="arrow"/>HTTP</button>
          <button aria-pressed={!protocol()&&!suite()&&!target()&&!collection()&&socket()} disabled={!book()?.websocket} onClick={()=>mode(true)}><Icon name="stream"/>WebSocket</button>
          <button aria-pressed={collection()} disabled={!project()} onClick={()=>{use("");suites(false);targets(false);collections(true)}}><Icon name="files"/>Collections</button>
          <button aria-pressed={suite()} disabled={!project()} onClick={()=>{use("");targets(false);collections(false);suites(true)}}><Icon name="check"/>Suites</button>
          <For each={Object.keys(protocols).filter(k=>project()?.active?.services.some(v=>v.kind===k))}>{k=>
            <button aria-pressed={protocol()===k} onClick={()=>{mode(false);use(k)}}>{protocols[k]}</button>}</For>
          <Show when={p.workspace.client_targets}><button aria-pressed={target()} onClick={()=>{use("");suites(false);collections(false);targets(true)}}><Icon name="shield"/>Targets</button></Show>
        </div>
        <button class="bare" onClick={()=>p.go("API Studio")}>API Studio <Icon name="right"/></button>
      </div>
      <Show when={!protocol()} fallback={<ProtocolClient kind={protocol()} api={p.api} project={project()!} base={p.workspace.service}/>}>
      <Show when={!suite()} fallback={<Suspense fallback={<p>Loading suites…</p>}><Suites {...p} project={project()!} draft={http()}/></Suspense>}>
      <Show when={!target()} fallback={<Suspense fallback={<p>Loading target grants…</p>}><Targets api={p.api}/></Suspense>}>
      <Show when={book()&&!project()?.active}><p class="banner">Activate a project in API Studio to use the simulator’s routes.</p></Show>
      <Show when={!collection()} fallback={<Suspense fallback={<p>Loading collections…</p>}>
        <Collections {...p} project={project()!} draft={http()} onRequest={v=>{edit(v);mode(false)}}/>
      </Suspense>}>
      <div class="client-bar box">
        <Address {...fields}/>
        <div class="cluster">
          <button onClick={inspect} disabled={busy()}><Icon name="eye"/>Preview</button>
          <Show when={socket()?connected():pending()} fallback={<button class="primary" onClick={submit} disabled={busy()||!book()}>{socket()?"Connect":"Send"} <Icon name="arrow"/></button>}>
            <button class="destructive" disabled={busy()} onClick={()=>socket()?wsAction("close"):stop(pending()!.id)}><Icon name="stop"/>{socket()?"Disconnect":"Cancel request"}</button>
          </Show>
        </div>
      </div>
      <Show when={peerLimited()}><p class="banner">This peer permits one-time HTTP results. The host can enable retention and socket inspection with --client-peer-capture.</p></Show>
      <Show when={issue()}><p class="warning" role="alert">{issue()}</p></Show>
      <div class="two">
        <Panel title={socket()?"Handshake":"Request"} tools={<span class="tag">Local only</span>}>
          <Show when={options().length}>
            <select aria-label="Load active endpoint" value="" onChange={e=>{
              const v=options()[Number(e.currentTarget.value)]
              if(v)set(v)
              e.currentTarget.value=""
            }}><option value="">Load an active endpoint…</option><For each={options()}>{(option,i)=><option value={i()}>{option.method} {option.url}</option>}</For></select>
          </Show>
          <RequestFields {...fields}/>
          <div class="svc-base">
            <Show when={!socket()} fallback={<small>Use a service path and one subprotocol. Reconnect uses the original handshake.</small>}>
              <label class="svc-check"><input type="checkbox" checked={draft().keep} disabled={!!peerLimited()} onChange={e=>set({keep:e.currentTarget.checked})}/>Keep response for comparison</label>
              <small>Only synthetic data. Kept responses stay in this process until cleared or evicted.</small>
            </Show>
          </div>
        </Panel>
        <Panel title={preview()?"Request preview":socket()?"Messages":"Response"} tools={
          <Show when={preview()} fallback={<Show when={!socket()&&response()}><span class="tag">Request #{response()?.id}</span></Show>}>
            <button class="bare" onClick={()=>wire(undefined)}>Close preview</button></Show>}>
          <Switch fallback={<div class="svc-empty client-empty"><div class="svc-emblem"><Icon name={socket()?"stream":"arrow"} size={23}/></div>
            <b>{socket()?"Ready to connect":"Ready to send"}</b>
            <small>{socket()?"Connect to see incoming and outgoing messages.":"Preview the resolved request or send it to your local service."}</small></div>}>
            <Match when={preview()}><pre aria-label="Wire preview">{pretty(preview())}</pre></Match>
            <Match when={socket()&&channel()}>
              <Show when={!connected()}><div class="cluster"><button onClick={()=>wsAction("reconnect")}>Reconnect</button>
                <Show when={channel()?.resumable}><button class="primary" onClick={()=>wsAction("reconnect",{resume:true})}>Resume session</button></Show></div></Show>
              <Console row={channel()!} act={wsAction} notice={notice()}/>
            </Match>
            <Match when={!socket()&&pending()}><div class="svc-empty">
              <progress/><b>Sending request #{pending()?.id}</b><small>{number(pending()?.progress?.bytes??0)} B · {pending()?.progress?.chunks??0} {pending()?.progress?.chunks===1?"chunk":"chunks"} received</small>
            </div></Match>
            <Match when={!socket()&&response()}><Response row={response()!}/></Match>
          </Switch>
        </Panel>
      </div>
      <Panel title="Private history" tools={<div class="cluster">
        <button class="bare" aria-label="Refresh history" onClick={()=>void run(async()=>{await refresh()})}><Icon name="reload"/></button>
        <button onClick={clear} disabled={busy()}><Icon name="trash"/>Clear and stop</button></div>}>
        <For each={book()?.running}>{id=><div class="pair"><b>Request #{id} pending</b><button onClick={()=>stop(id)}>Stop #{id}</button></div>}</For>
        <Show when={comparison()}>{v=><div class="banner" role="status">Status {v().same_status?"matches":"differs"} · Headers {v().same_headers?"match":"differ"} · {v().same_body?"Identical body":"First difference at byte "+v().first_byte} · {v().bytes.join(" vs ")} B</div>}</Show>
        <Show when={first()}><p>Comparing against #{first()}. Choose another kept request. <button class="bare" onClick={()=>{pin(undefined);report(undefined)}}>Unpin</button></p></Show>
        <div class="client-history">
          <For each={book()?.entries} fallback={<small>Up to 24 recent HTTP requests. Clear to forget responses, reset the editor and close client connections.</small>}>
            {row=><div class="client-record"><div class="cluster">
              <small>#{row.id}</small><span class="svc-method" data-verb={row.method}>{row.method}</span>
              <b>{row.status??label(row.state)}</b><small>{ms(row.elapsed_us)}</small><small>{number(row.bytes)} B</small>
            </div><div class="cluster">
              <Show when={row.available} fallback={<small>Metadata only</small>}>
                <button class="bare" onClick={()=>void run(async()=>{const value=await call<Transfer>("result",{id:row.id});mode(false);show(value)})}>View #{row.id}</button>
                <button disabled={busy()||first()===row.id} onClick={()=>{
                  if(!first())pin(row.id)
                  else void run(async()=>{report(await call<Comparison>("compare",{first:first(),second:row.id}))})
                }}>{first()?"Compare #":"Pin #"}{row.id}</button>
              </Show>
            </div></div>}
          </For>
        </div>
      </Panel>
      </Show>
      </Show>
      </Show>
      </Show>
    </Show>
  </div>
}
