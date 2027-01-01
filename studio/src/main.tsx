import {ErrorBoundary,For,Show,createSignal,onCleanup,onMount,batch,createMemo} from "solid-js"
import {render} from "solid-js/web"
import {Api,Failure,exportBlocked,dismissExportWarning,Row,Workspace,ChangePage,every,number} from "./api"
import {Brand,Icon,SignalArt} from "./icons"
import {Requests} from "./requests"
import {Sections,Section,navigation} from "./sections"
import {demo,exampleRows} from "./sample"
import {useUpdates,UpdateNotice} from "./updates"
import "./style.css"

type Login={api:Api;workspace:Workspace;local?:boolean}

function Studio(p:{login:Login;lock:()=>void}){
  const api=p.login.api
  const [workspace,setWorkspace]=createSignal(p.login.workspace)
  const owner=workspace().role==="owner"
  const updates=useUpdates(api,owner)
  const sample=workspace().role==="sample"
  const [page,setPage]=createSignal<Section>(owner&&workspace().services?"API Studio":"Requests")
  const [menu,setMenu]=createSignal(false)
  const [compact,setCompact]=createSignal(location.hash==="#compact")
  const [rows,setRows]=createSignal<Row[]>(sample?exampleRows:[])
  const [total,setTotal]=createSignal(rows().length)
  const [paused,setPaused]=createSignal(false)
  const [finished,setFinished]=createSignal<ChangePage["finished"]>()
  const [warning,setWarning]=createSignal("")
  const [gap,setGap]=createSignal(false)
  let cursor:number|undefined
  let run=0
  let active:AbortController|undefined
  let retry=0
  let main!:HTMLElement
  const allowed=navigation.map(group=>group.filter(([item])=>owner||item==="Requests"||item==="Overview"))
  function go(to:Section){
    if(!allowed.flat().some(([s])=>s===to))return
    setPage(to)
    setMenu(false)
    main.focus()
    main.scrollTop=0
  }
  async function refresh(){
    if(sample||finished())return
    try{setWorkspace(await api.get("workspace"))}
    catch(e){if(e instanceof Failure&&e.status===401)p.lock()}
  }
  function update(data:ChangePage){
    const received=new Map((data.reset?[]:rows()).map(row=>[row.id,row]))
    for(const r of data.records)received.set(r.id,r)
    const list=[...received.values()].filter(r=>r.id>=data.oldest).sort((a,b)=>b.id-a.id).slice(0,64)
    cursor=data.cursor
    batch(()=>{
      setRows(list);setTotal(data.total)
      if(data.gap)setGap(true)
      const summary=data.finished
      if(summary){
        setFinished(summary)
        setWorkspace(w=>({...w,clock:{...w.clock,now_ms:summary.ms}}))
        stop()
      }
      setWarning("")
    })
  }
  function stop(){
    ++run
    active?.abort()
    clearTimeout(retry)
  }
  async function start(){
    if(sample||paused()||finished())return
    stop()
    const current=run
    active=new AbortController()
    let delay=200
    try{
      await api.changes(cursor,active.signal,data=>{if(current===run)update(data)})
    }catch(e){
      if(current!==run)return
      delay=1600
      if(e instanceof Failure&&e.status===429){
        try{
          const snap=await api.get("requests")
          if(current===run){
            setRows(snap.records.toReversed());setTotal(snap.evicted+snap.records.length)
            setWarning("Live listeners are busy. Showing a recent snapshot while reconnecting.")
          }
        }catch{if(current===run)setWarning("Connection lost. Reconnecting…")}
      }else setWarning("Connection lost. Reconnecting…")
    }finally{
      if(current===run)retry=window.setTimeout(()=>void start(),delay)
    }
  }
  function toggle(){
    if(paused()){setPaused(false);void start()}
    else{stop();setPaused(true)}
  }
  async function lockStudio(){
    if(owner && p.login.local){
      try{await api.post("lock-studio",{})}
      catch{setWarning("Could not lock the service. Stop it in the terminal to end all sessions.");return}
    }
    p.lock()
  }
  function keyboard(e:KeyboardEvent){
    if(e.key==="Escape")setMenu(false)
    if(e.altKey&&e.key==="1"){e.preventDefault();go("Overview")}
    if(e.altKey&&e.key==="2"){e.preventDefault();go("Requests")}
  }
  onMount(()=>{void start();document.addEventListener("keydown",keyboard)})
  onCleanup(()=>{stop();api.dispose();dismissExportWarning();document.removeEventListener("keydown",keyboard)})
  every(5500,()=>{if(!paused())void refresh()})
  const now=createMemo(()=>workspace().clock)
  return <div class="shell" classList={{compact:compact()&&!menu(),expanded:menu()}}>
    <a class="skip" href="#content">Skip to content</a>
    <Show when={menu()}><button aria-label="Close navigation" class="scrim" onClick={()=>setMenu(false)}/></Show>
    <aside class="sidebar">
      <Brand/>
      <nav aria-label="Workspace">
        <For each={allowed}>{(group,i)=><Show when={group.length}>
          <div class="navgroup">
            <div>{["Monitor","Configure","Workspace"][i()]}</div>
            <For each={group}>{([title,glyph])=>
              <button aria-current={page()===title?"page":undefined} onClick={()=>go(title)}>
                <Icon name={glyph} size={18}/>{title}
                <Show when={title==="Requests"&&total()}><span class="navcount">{number(total())}</span></Show>
              </button>
            }</For>
          </div>
        </Show>}</For>
      </nav>
      <div class="side-end"><div class="cluster"><Icon name="shield" size={18}/><b>{sample?"Sample workspace":workspace().lan?"LAN provider":workspace().offline===false?"Dev targets":"Local only"}</b></div>
        <span>{sample?"No live connection":"Version "+workspace().version+" · HTTP"}</span>
      </div>
    </aside>
    <div class="surface">
      <header class="head">
        <button class="bare hamburger" aria-label="Open navigation" aria-expanded={menu()} onClick={()=>setMenu(true)}><Icon name="menu" size={21}/></button>
        <button class="bare project" onClick={()=>go(owner?(workspace().services?"API Studio":"Projects"):"Overview")}>
          <Icon name="box" size={19}/><Show when={owner&&workspace().services} fallback={<><b>{workspace().project.id??"Local project"}</b><span class="tag">r{workspace().project.revision}</span></>}><b>Local services</b></Show>
        </button>
        <span class="stretch"/>
        <Show when={!sample}>
          <button class="bare clock" title="Control provider time" disabled={!owner} onClick={()=>go("Settings")}>
            <Icon name="clock" size={16}/>{now().paused?"Virtual · "+number(now().now_ms)+" ms":"Wall time"}
          </button>
        </Show>
        <div class="access"><Icon name={owner?"keys":"eye"} size={16}/>{owner?"Owner":sample?"Sample · read only":"Read only"}</div>
        <button class="bare collapse" aria-pressed={compact()} title="Toggle compact inspector" aria-label="Compact inspector" onClick={()=>{setCompact(!compact());go("Requests")}}><Icon name="grid"/></button>
        <button class="lock" onClick={()=>void lockStudio()}><Icon name="lock" size={15}/>{sample?"Exit":"Lock"}</button>
      </header>
      <main ref={main} id="content" tabindex="-1">
        <UpdateNotice updates={updates} settings={()=>go("Settings")}/>
        <Show when={exportBlocked()}>
          <div class="banner pair" role="alert">
            <span>Export blocked. Remove credentials or private markers from your draft and try again.</span>
            <button class="bare" aria-label="Dismiss export warning" onClick={dismissExportWarning}><Icon name="close"/></button>
          </div>
        </Show>
        <Show when={warning()}><div class="banner" role="status">{warning()}</div></Show>
        <Show when={gap()&&!finished()}><div class="banner pair" role="status">
          <span>Some requests expired before display. Showing the latest 64.</span><button class="bare" onClick={()=>setGap(false)} aria-label="Dismiss gap"><Icon name="close"/></button>
        </div></Show>
        <ErrorBoundary fallback={(_,reset)=><div class="banner">This view is unavailable. <button onClick={reset}>Try again</button></div>}>
          <Show when={page()==="Requests"} fallback={<Sections updates={updates} page={page()} api={api} workspace={workspace()} rows={rows()} total={total()} go={go} refresh={()=>void refresh()}/>}>
            <Requests go={go} demo={workspace().project.id==="preview"} api={api} role={workspace().role} finished={finished()?.stop} rows={rows()} total={total()} paused={paused()} disconnected={!!warning()} toggle={toggle} compact={compact()}/>
          </Show>
        </ErrorBoundary>
      </main>
    </div>
  </div>
}

function App(){
  const [login,setLogin]=createSignal<Login>()
  const [busy,setBusy]=createSignal(false)
  const [warning,setWarning]=createSignal("")
  let keyField!:HTMLInputElement
  let picker!:HTMLInputElement
  let generation=0
  function lock(reason=""){
    generation++
    setLogin(undefined)
    setBusy(false)
    setWarning(reason)
  }
  async function connect(raw:string,local=false){
    const value=raw.trim()
    if(keyField)keyField.value=""
    if(!(local?/^mock-studio-[a-f0-9]{48}$/:/^mock-(?:owner|viewer)-[a-f0-9]{48}$/).test(value)){
      setWarning("Use a current owner or viewer key from the control service.")
      return
    }
    setBusy(true)
    const version=++generation
    const api=new Api(value,()=>{if(generation===version)lock("Key expired or rejected. Reconnect with a current credential.")})
    try{
      const workspace=await api.get("workspace")
      if(generation===version){setWarning("");setLogin({api,workspace,local})}
    }catch{
      api.dispose()
      if(generation===version)setWarning("Could not connect to the local service.")
    }finally{if(generation===version)setBusy(false)}
  }
  async function fromFile(){
    const file=picker.files?.[0]
    picker.value=""
    if(!file)return
    const version=generation
    try{
      if(file.size>4096)throw new Error()
      const data=JSON.parse(await file.text())
      const owner=data.owner??data.viewer
      if(typeof owner!=="string")throw new Error()
      if(version===generation)void connect(owner)
    }catch{setWarning("Choose the small JSON credential file created at startup.")}
  }
  function samples(){
    generation++
    setWarning("")
    setLogin({api:new Api("",()=>{}),workspace:demo})
  }
  const [starting,begin]=createSignal(!document.documentElement.hasAttribute("data-sample"))
  if(!starting())samples()
  onMount(async()=>{
    if(!starting())return
    try{
      const res=await fetch("/control/v1/local-session",{
        method:"POST",mode:"same-origin",credentials:"omit",cache:"no-store",redirect:"error",
        headers:{"X-Antigem-Studio":"connect"},signal:AbortSignal.timeout(5000)
      })
      if(res.ok){
        const session=await res.json()
        if(session?.session)await connect(session.session,true)
      }
    }catch{setWarning("Could not open Studio. Check that the local server is still running.")}
    finally{begin(false)}
  })
  return <Show when={login()} keyed fallback={
    <Show when={!starting()} fallback={<div class="empty" role="status">Opening Studio…</div>}>
    <div class="entrance">
      <section class="splash"><Brand/><SignalArt/>
        <div class="splashtext"><h2>Test your app.<br/>Control every reply.</h2>
          <p>Mock APIs and AI models, exchange network messages and replay failures on your machine.</p></div>
        <div class="protocols"><span>HTTP APIs</span><i/><span>AI models</span><i/><span>Network</span></div>
      </section>
      <section class="welcome">
        <div class="host"><i/>Local service <code>{location.host}</code></div>
        <form onSubmit={e=>{e.preventDefault();void connect(keyField.value)}}>
          <span class="seal"><Icon name="lock" size={22}/></span>
          <h1>Open your studio</h1>
          <p>Studio is locked. Choose the session file or enter a key. Restart the local app with antigem-mock ui to start fresh.</p>
          <input type="file" hidden ref={picker} accept=".json" onChange={fromFile}/>
          <button type="button" class="primary" disabled={busy()} onClick={()=>picker.click()}><Icon name="upload"/>Choose credential file</button>
          <div class="or">or enter a key</div>
          <div class="entry"><input type="password" ref={keyField} aria-label="Owner key" autocomplete="off" placeholder="Owner or viewer key" required/>
            <button type="submit" disabled={busy()}>Connect</button>
          </div>
          <Show when={warning()}><p class="warning" role="alert">{warning()}</p></Show>
          <small><Icon name="shield" size={15}/>Keys stay in memory until you lock the studio.</small>
          <button class="bare sample" type="button" onClick={samples}>Explore sample traffic <Icon name="arrow" size={15}/></button>
        </form>
      </section>
    </div>
    </Show>
  }>{current=><Studio login={current} lock={()=>lock()}/>}</Show>
}
render(()=><App/>,document.getElementById("app")!)
