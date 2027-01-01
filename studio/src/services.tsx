import {For,Index,Show,Switch,Match,createMemo,createSignal,onMount,lazy,Suspense} from "solid-js"
import {type Context,Panel} from "./sections"
import {download,errorText} from "./api"
import {pretty,differences,type Json} from "./doc"
import {Icon} from "./icons"
import {Access,Decisions,LiveQueue} from "./service-controls"
import {Endpoints,blank} from "./service-editor"
import {templates,operation,sampleFor,type Dict,type Endpoint,type Job,type Profile,type Project,type Review,type Rule,type View} from "./service-types"
import "./services.css"
import Database from "./service-database"
import {ProtocolEditor,protocols} from "./protocols"
import {SocketEditor,SocketConsole} from "./service-sockets"

const Starters=lazy(()=>import("./service-starters"))
const Git=lazy(()=>import("./service-git"))
const Reference=lazy(()=>import("./service-reference"))
const Analysis=lazy(()=>import("./service-traces"))
const Actions=lazy(()=>import("./service-actions"))
const Scripts=lazy(()=>import("./service-scripts"))
const Scheduler=lazy(()=>import("./service-jobs"))
const Journeys=lazy(()=>import("./service-journeys"))
const Flows=lazy(()=>import("./service-flows"))
type Draft={project:Project;expected:number;label:string}
type Page="Design"|"Starters"|"Test"|"Database"|"Flows"|"Scheduler"|"Scripts"|"Actions"|"Analysis"|"Journeys"|"Sockets"|"Live replies"|"Assistants"|"Activity"|"Source"|"Files"|"Reference"|"Git"
const tabs:Page[]=["Design","Starters","Test","Database","Flows","Scheduler","Scripts","Actions","Analysis","Journeys","Sockets","Live replies","Assistants","Activity","Source","Files","Reference","Git"]
const key="service-project-v1"
const fresh=():Project=>({schema:"antigem.services/v1",id:"shop",services:[
  {kind:"http",id:"api",document:{schema:"antigem.routes/v2",routes:[blank(1)]}}
]})
function response(v:string){
  const decoded=new TextDecoder().decode(Uint8Array.from(atob(v),c=>c.charCodeAt(0)))
  try{return pretty(JSON.parse(decoded))}catch{return decoded}
}
export default function Services(p:Context){
  const [view,setView]=createSignal<View>()
  const [draft,setDraft]=createSignal<Draft|undefined>(p.api.drafts.get(key) as Draft|undefined)
  const [history,setHistory]=createSignal<Draft[]>([])
  const [revisionLog,log]=createSignal<{version:number;id:string;project:Project}[]>([])
  const [busy,lock]=createSignal(false)
  const [message,say]=createSignal("")
  const [problem,issue]=createSignal("")
  const [template,setTemplate]=createSignal("pricing")
  const [active,setActive]=createSignal<Page>(p.api.drafts.has(key+"-source")?"Source":"Design")
  const [selected,selectService]=createSignal(0)
  const [routeIndex,selectRoute]=createSignal(0)
  const [review,approve]=createSignal<Review>()
  const [input,setInput]=createSignal("")
  const [versus,setVersus]=createSignal("")
  const [output,setOutput]=createSignal<Review>()
  const [source,setSource]=createSignal(String(p.api.drafts.get(key+"-source")??""))
  const [slot,setSlot]=createSignal("shop")
  const [fileVersion,setFileVersion]=createSignal<{slot:string;revision:number;project:Project}>()
  const [save,stage]=createSignal<{request:Dict;review:string;impact:string[]}>()
  const [compare,setCompare]=createSignal(false)
  const [collection,setCollection]=createSignal("")
  const [dataResult,setDataResult]=createSignal<Dict>()
  const project=()=>draft()?.project
  const profile=()=>project()?.services[selected()]
  const routes=()=>profile()?.document?.routes??[]
  const endpoint=()=>routes()[routeIndex()]
  const stale=()=>draft()?.expected!==view()?.revision
  const switchProject=()=>!!view()?.active&&view()?.active?.id!==project()?.id
  const fields=()=>profile()?.database?.collections
  const common={api:p.api,work,notice:say,issue}
  async function work(fn:()=>Promise<void>){
    if(busy())return
    lock(true);issue("");say("")
    try{await fn()}catch(e){
      issue(e instanceof SyntaxError?"Check your JSON syntax. Your draft is still available.":errorText(e))
    }finally{lock(false)}
  }
  function resetInputs(){
    const s=profile()
    if(!s)return
    const sample=sampleFor(s,endpoint())
    setInput(pretty(sample))
    setVersus(pretty({...sample,timeline:{turn:2,actor:"slow"}}))
    setOutput(undefined)
    setCollection(Object.keys(s.database?.collections??{})[0]??"")
    setDataResult(undefined)
  }
  function remember(next:Draft,push=true){
    const previous=draft()
    if(previous&&push)setHistory(h=>[previous,...h].slice(0,24))
    setDraft(next);p.api.drafts.set(key,next)
    approve(undefined);stage(undefined);setOutput(undefined);issue("");say("")
  }
  function replace(project:Project,label:string){
    remember({project,expected:view()?.revision??0,label})
    selectService(0);selectRoute(0);resetInputs();setSource(pretty(project))
  }
  function change(fn:(s:Profile,r:Endpoint)=>void){
    const old=draft()
    if(!old||stale())return
    const project=structuredClone(old.project),s=project.services[selected()]
    if(!s)return
    fn(s,s.document?.routes[routeIndex()]!)
    remember({...old,project})
  }
  async function load(){
    const now=await p.api.read<View>("services")
    setView(now)
    if(now.active&&!revisionLog().some(v=>v.version===now.revision)){
      log(items=>[{version:now.revision,id:now.active!.id,project:now.active!},...items].slice(0,12))
    }
    if(stale())approve(undefined)
  }
  async function starter(){
    const name=template()
    if(name==="blank")replace(fresh(),"New API")
    else{
      const result=await operation<{project:Project}>(p.api,{action:"templates",name})
      replace(result.project,templates.find(t=>t.name===name)?.title??name)
    }
    setFileVersion(undefined)
    setActive("Design")
  }
  onMount(()=>{
    if(p.workspace.services)void work(async()=>{
      await load()
      if(!draft()){
        const live=view()?.active
        if(live)replace(live,"Live project")
        else await starter()
      }else resetInputs()
    })
  })
  function tab(next:Page){
    if(active()==="Source"&&source()!==pretty(project())&&next!=="Source"){
      issue("Review the edited source or discard the source edits before leaving.");return
    }
    if(next==="Source"&&active()!=="Source")setSource(pretty(project()))
    if(next==="Test"&&active()!=="Test")resetInputs()
    setActive(next);say("");issue("")
  }
  async function check(){
    const d=draft()
    if(!d)return
    approve(undefined)
    const raw=active()==="Source"?source():pretty(d.project)
    JSON.parse(raw)
    const result=await p.api.post<Review>("services",'{"action":"preview","expected":'+d.expected+',"project":'+raw+'}')
    if(active()==="Source"){
      replace(result.project,"Edited source")
      setSource(pretty(result.project));p.api.drafts.delete(key+"-source")
    }
    approve(result);say("Review complete. Check the changes before activating.")
  }
  async function activate(){
    const v=review()
    if(!v)return
    await p.api.post("services",{action:"activate",expected:v.revision,project:v.project,reviewed:v.review})
    await load()
    replace(v.project,"Live project");say("Service active at revision "+view()?.revision)
    setHistory([])
  }
  async function lifecycle(action:"restore"|"drain"){
    await p.api.post("services",{action,expected:view()?.revision})
    await load()
    const live=view()?.active
    if(live)replace(live,"Restored revision")
    else if(draft())remember({...draft()!,expected:view()!.revision})
    say(action==="restore"?"Previous service restored.":"New requests are stopped.")
  }
  function undo(){
    const older=history()[0]
    if(!older)return
    setHistory(history().slice(1));remember(older,false);selectRoute(0);selectService(0)
    setSource(pretty(older.project));resetInputs()
  }
  function add(){
    if(!profile()?.document)return
    const n=routes().length
    change(s=>{
      let serial=n+1
      while(s.document!.routes.some(r=>r.id==="endpoint"+serial||r.path==="/sample-"+serial))serial++
      s.document!.routes.push(blank(serial))
    })
    selectRoute(n);resetInputs()
  }
  async function test(){
    const d=draft()
    if(!d)return
    JSON.parse(input());if(compare())JSON.parse(versus())
    const combined=JSON.stringify({action:"preview",project:d.project,expected:d.expected}).slice(0,-1)
      +',"sample":'+input()+(compare()?',"versus":'+versus():"")+'}'
    setOutput(await p.api.post<Review>("services",combined))
  }
  async function readData(){
    const def=profile()?.database
    if(!def||!collection())return
    const config=def.collections[collection()]
    setDataResult(await p.api.post<Dict>("services",{action:"data_call",expected:view()?.revision,request:{
      service:profile()!.id,tenant:"default",run:"main",actor:"default",method:"GET",preview:true,
      path:"/"+def.mount+"/"+(config?.path??collection())+"?limit=10"}}))
  }
  function apply(job:Job,rule:Rule){
    const s=profile()
    if(!s||s.id!==job.service||!routes().some(r=>r.id===job.route)||stale()){
      issue("The captured rule is downloaded. Open its original route to apply it.");return
    }
    change(service=>{service.behaviors={...service.behaviors,[job.route]:{branches:[rule]}}})
    selectRoute(routes().findIndex(v=>v.id===job.route));setActive("Design")
    say("Reply added to the draft. Review the change before activation.")
  }
  async function openFile(){
    const file=await p.api.post<{summary:{revision:number};project:Project}>("service-files",{action:"project_open",slot:slot()})
    replace(file.project,"Saved design")
    setFileVersion({slot:slot(),revision:file.summary.revision,project:file.project})
    setActive("Design");say("Loaded a saved design. Activation is separate.")
  }
  async function saveFile(){
    const current=project(),old=fileVersion()
    if(!current)return
    if(old?.slot!==slot()){
      const summary=await p.api.post<{revision:number}>("service-files",{action:"project_create",slot:slot(),project:current})
      setFileVersion({slot:slot(),revision:summary.revision,project:current});say("Saved a new portable project.");return
    }
    if(old.project.id!==current.id){issue("Use a new folder for a different project ID.");return}
    if(save()){
      const next=await p.api.post<{revision:number}>("service-files",{...save()!.request,action:"project_save",reviewed:save()!.review})
      setFileVersion({slot:slot(),revision:next.revision,project:current});stage(undefined);say("Saved the reviewed files.");return
    }
    const changes:Dict[]=current.services.map(value=>({op:"put",kind:"services",value}))
    for(const oldService of old.project.services)if(!current.services.some(s=>s.id===oldService.id))changes.push({op:"remove",kind:"services",id:oldService.id})
    const request={slot:slot(),expected:old.revision,changes}
    const plan=await p.api.post<{review:string;impact:string[]}>("service-files",{...request,action:"project_draft"})
    stage({...plan,request})
  }
  const differencesToLive=createMemo(()=>review()?differences((view()?.active??null) as unknown as Json,review()?.project as unknown as Json):[])
  const body=()=>output()?.response?.base64
  return <Show when={p.workspace.services} fallback={
    <Panel title="Start API Studio"><p>Start a local service profile to design endpoints and test a backend. This keeps your current chat session unchanged.</p>
      <code class="svc-command">antigem-mock ui --services</code>
      <div class="cluster"><button onClick={()=>p.go("Custom APIs")}>Open custom routes</button></div>
    </Panel>}>
    <section class="svc stack">
      <div class="svc-strip">
        <div class="cluster"><div class="svc-emblem"><Icon name="providers" size={22}/></div>
          <div><b>{project()?.id??"Loading project"}</b><small>{draft()?.label} · {view()?.storage} storage</small></div>
          <span class="tag">{view()?.active?"Live r"+view()?.revision:"Draft only"}</span></div>
        <div class="cluster">
          <button disabled={busy()} onClick={()=>void work(load)}>Refresh</button>
          <button disabled={!history().length||busy()} onClick={undo}>Undo</button>
          <button disabled={!draft()||busy()||stale()} onClick={()=>void work(check)}>Review changes</button>
          <button class="primary" disabled={!review()||busy()||stale()||switchProject()} onClick={()=>void work(activate)}>Activate</button>
        </div>
      </div>
      <div class="svc-nav" aria-label="Service tools"><For each={tabs}>{title=>
        <button aria-pressed={title===active()} onClick={()=>tab(title)}>{title}</button>
      }</For></div>
      <Show when={message()}><div class="svc-notice" role="status">{message()}</div></Show>
      <Show when={problem()}><p class="warning" role="alert">{problem()}</p></Show>
      <Show when={draft()&&stale()}><div class="cluster warning">Another operator changed the service. Your draft is preserved.
        <button onClick={()=>{remember({...draft()!,expected:view()!.revision});say("Review the new differences before activating.")}}>Compare with latest</button></div></Show>
      <Show when={review()}>{r=><Panel title={"Review against revision "+r().revision}>
        <div class="cluster"><For each={r().diff.added}>{v=><span class="badge">Add {v}</span>}</For>
        <For each={r().diff.changed}>{v=><span class="tag">Edit {v}</span>}</For>
        <For each={r().diff.removed}>{v=><span class="warning">Remove {v}</span>}</For>
        <small>{r().lint.length} notices · {differencesToLive().length} differences · {r().review.slice(0,12)}</small></div>
        <details><summary>Inspect full review</summary><pre>{pretty({paths:differencesToLive(),routes:r().generated_routes,lint:r().lint,project:r().project})}</pre></details>
        <Show when={switchProject()}><div class="cluster"><p>Stop the current project before switching IDs, then review this draft again.</p>
          <button onClick={()=>void work(()=>lifecycle("drain"))}>Stop current project</button></div></Show>
        <small>Activation resets temporary grants, upload handles and request history for matching.</small>
      </Panel>}</Show>
      <Show when={draft()&&view()}><Switch>
        <Match when={active()==="Starters"}>
          <Suspense fallback={<p>Loading starter projects…</p>}><Starters api={p.api} view={view()!} files={!!p.workspace.files}
            busy={busy} work={work} issue={issue} exit={()=>tab("Design")} reference={()=>tab("Reference")}
            install={(g,folder)=>{
              replace(g.project,g.title)
              setSlot(folder?.slot??g.id)
              setFileVersion(folder?{...folder,project:g.project}:undefined)
              tab("Design")
              say("Starter ready. Review changes, activate and return to Starters to run the collection.")
            }}/>
          </Suspense>
        </Match>
        <Match when={active()==="Design"}>
          <div class="svc-grid">
            <div class="stack">
              <Panel title="Project starter">
                <button class="guide-start" onClick={()=>tab("Starters")} disabled={busy()}><Icon name="project" size={16}/>Guided projects</button>
                <label>Template<select value={template()} onChange={e=>setTemplate(e.currentTarget.value)}>
                  <option value="blank">Blank API</option><For each={templates}>{t=><option value={t.name}>{t.title}</option>}</For>
                </select></label>
                <small>{templates.find(t=>t.name===template())?.detail??"One editable endpoint"}</small>
                <button onClick={()=>void work(starter)} disabled={busy()}>Use template</button>
              </Panel>
              <Panel title="Endpoints" tools={<button class="bare" disabled={!profile()?.document||stale()} onClick={add}>+ Add</button>}>
                <label>Service<select value={selected()} onChange={e=>{selectService(Number(e.currentTarget.value));selectRoute(0);resetInputs()}}>
                  <Index each={project()?.services}>{(s,i)=><option value={i}>{s().id}</option>}</Index>
                </select></label>
                <Index each={routes()} fallback={<small>{fields()?"Generated from collections":"No custom endpoints"}</small>}>
                  {(item,i)=><button class="svc-item" aria-pressed={i===routeIndex()} onClick={()=>{selectRoute(i);resetInputs()}}>
                    <span class="svc-method" data-verb={item().method}>{item().method}</span><code>{item().path}</code>
                  </button>}
                </Index>
                <div class="svc-base"><small>Base URL</small><code>{p.workspace.service}/services/v1/{profile()?.id}</code></div>
              </Panel>
            </div>
            <div class="stack">
              <Show when={fields()}>{tables=><Panel title="Generated resources">
                <p>Routes under /{profile()?.database?.mount} use the private data store.</p>
                <For each={Object.keys(tables())}>{id=><div class="svc-item line"><b>{id}</b>
                  <code>/{profile()?.database?.mount}/{String(tables()[id]?.path??id)}</code></div>}</For>
                <button onClick={()=>tab("Test")}>Inspect saved rows</button>
              </Panel>}</Show>
              <Show when={profile()&&protocols[profile()!.kind]}>
                <ProtocolEditor api={p.api} revision={view()?.revision??0} service={profile()!} base={p.workspace.service} issue={issue} change={config=>change(s=>{s.config=config})}
                  open={()=>{p.api.drafts.set("client-protocol",profile()!.kind);p.go("API Client")}}/>
              </Show>
              <Show when={profile()?.kind==="socket"}><SocketEditor service={profile()!} base={p.workspace.service}
                issue={issue} change={config=>change(s=>{s.config=config})} show={()=>tab("Sockets")}/></Show>
              <Show when={endpoint()&&profile()} fallback={<Show when={!fields()&&profile()?.kind!=="socket"&&!protocols[profile()?.kind??""]}><Panel title="Service"><p>Add an HTTP endpoint or edit this service in Source.</p></Panel></Show>}>
                <Panel title={endpoint()?.id??"Endpoint"} tools={<span class="tag">{profile()?.document?.schema}</span>}>
                  <fieldset class="svc-unset" disabled={busy()||stale()}><Endpoints service={profile()!} route={endpoint()!} change={change} select={selectRoute} issue={issue}/></fieldset>
                  <div class="cluster"><button class="primary" onClick={()=>tab("Test")}><Icon name="scenarios"/>Try request</button><small>Dry runs leave service state unchanged.</small></div>
                </Panel>
              </Show>
            </div>
          </div>
        </Match>
        <Match when={active()==="Test"}>
          <Show when={fields()}><Panel title="Collection preview">
            <div class="cluster"><label>Collection<select value={collection()} onChange={e=>setCollection(e.currentTarget.value)}>
              <For each={Object.keys(fields()??{})}>{name=><option>{name}</option>}</For>
            </select></label><button disabled={!view()?.active||busy()} onClick={()=>void work(readData)}>Load rows</button></div>
            <Show when={!view()?.active}><small>Activate the database first.</small></Show>
            <Show when={dataResult()}><pre>{pretty(dataResult())}</pre></Show>
          </Panel></Show>
          <Show when={endpoint()}>
            <Panel title="Test the draft" tools={<label class="svc-check"><input type="checkbox" checked={compare()} onChange={e=>{setCompare(e.currentTarget.checked);setOutput(undefined)}}/>Compare inputs</label>}>
              <div classList={{two:compare()}}><label>Request A<textarea class="code-input" rows={12} spellcheck={false} value={input()} onInput={e=>{setInput(e.currentTarget.value);setOutput(undefined)}}/></label>
                <Show when={compare()}><label>Request B<textarea class="code-input" rows={12} spellcheck={false} value={versus()} onInput={e=>{setVersus(e.currentTarget.value);setOutput(undefined)}}/></label></Show>
              </div>
              <div class="cluster"><button class="primary" onClick={()=>void work(test)} disabled={busy()||stale()}>{compare()?"Compare requests":"Run preview"}</button>
                <button onClick={resetInputs}>Reset sample</button><small>No requests leave the simulator.</small></div>
            </Panel>
          </Show>
          <Show when={output()}>{o=><Panel title="Preview result" tools={<span class="badge" classList={{"svc-bad":(o().decision?.status??0)>=400}}>HTTP {o().decision?.status}</span>}>
            <Show when={o().decision?.selection}><div class="svc-flow"><span>{endpoint()?.id}</span><i>→</i><span>{o().decision?.selection?.branch??"Rejected"}</span><i>→</i><span>{o().decision?.bytes} bytes</span></div></Show>
            <Show when={o().comparison}>{c=><><p>{o().decision?.status} → {c().decision.status} · Changed bindings · {c().changed.join(", ")||"None"}. First byte difference · {c().first_byte??"None"}.</p>
              <div class="two"><pre>{pretty(o().decision)}</pre><pre>{pretty(c().decision)}</pre></div></>}</Show>
            <Show when={body()!==undefined}><pre>{response(body()!)}</pre></Show>
            <details><summary>Decision details</summary><pre>{pretty(o().decision)}</pre></details>
          </Panel>}</Show>
        </Match>
        <Match when={active()==="Analysis"}>
          <Suspense fallback={<p>Loading analysis…</p>}><Analysis api={p.api} view={view()!} work={work} say={say} issue={issue} busy={busy()} open={()=>p.go("API Client")}/></Suspense>
        </Match>
        <Match when={active()==="Actions"}>
          <Suspense fallback={<p>Loading actions…</p>}><Actions api={p.api} view={view()!} work={work} say={say} issue={issue} busy={busy()}/></Suspense>
        </Match>
        <Match when={active()==="Scripts"}>
          <Suspense fallback={<p>Loading JavaScript…</p>}><Scripts api={p.api} view={view()!} work={work} say={say} issue={issue} busy={busy()}/></Suspense>
        </Match>
        <Match when={active()==="Scheduler"}>
          <Suspense fallback={<p>Loading schedules…</p>}><Scheduler api={p.api} view={view()!} work={work} say={say} issue={issue} busy={busy()}
            starter={()=>void work(async()=>{setTemplate("jobs");await starter();setActive("Scheduler")})}/></Suspense>
        </Match>
        <Match when={active()==="Journeys"}>
          <Suspense fallback={<p>Loading journeys…</p>}><Journeys api={p.api} view={view()!} work={work} issue={issue}
            starter={()=>void work(async()=>{setTemplate("journey");await starter();setActive("Journeys")})}/></Suspense>
        </Match>
        <Match when={active()==="Flows"&&profile()}>
          <Suspense fallback={<p>Loading flow editor…</p>}>
            <Flows api={p.api} profile={profile()!} project={project()!} expected={draft()!.expected} work={work} say={say} issue={issue}
              busy={busy()} stale={stale()} apply={graph=>change(s=>{s.workflows=graph})}
              starter={()=>void work(async()=>{setTemplate("workflow");await starter();setActive("Flows")})}/>
          </Suspense>
        </Match>
        <Match when={active()==="Database"}><Database api={p.api} view={view()!} work={work} say={say} issue={issue}
          updated={async()=>{await load();const v=view()?.active;if(v)replace(v,"Migrated schema")}}
          start={()=>{setTemplate("shop");void work(starter)}}/></Match>
        <Match when={active()==="Sockets"}><SocketConsole {...common} view={view()!} base={p.workspace.service}
          start={()=>{setTemplate("sockets");void work(starter)}}/></Match>
        <Match when={active()==="Live replies"}><LiveQueue {...common} apply={apply}/></Match>
        <Match when={active()==="Assistants"}><Access {...common} busy={busy}/></Match>
        <Match when={active()==="Activity"}>
          <Decisions view={view()!} load={()=>void work(load)}/>
          <Panel title="Revision history" tools={<div class="cluster">
            <button disabled={!view()?.restore||busy()} onClick={()=>void work(()=>lifecycle("restore"))}>Restore prior revision</button>
            <button disabled={!view()?.active||busy()} onClick={()=>void work(()=>lifecycle("drain"))}>Drain service</button></div>}>
            <For each={revisionLog()} fallback={<p>No revisions observed yet.</p>}>{v=><div class="cluster line"><b>Revision {v.version}</b>
              <code>{v.id}</code><span class="stretch"/><button onClick={()=>{replace(v.project,"Revision "+v.version);tab("Design")}}>Copy to draft</button></div>}</For>
          </Panel>
        </Match>
        <Match when={active()==="Reference"}>
          <Show when={view()!.active} fallback={<Panel title="Reference"><p>Activate a reviewed design to generate its reference.</p></Panel>}>
            <Suspense fallback={<p>Loading reference…</p>}><Reference api={p.api} revision={view()!.revision}/></Suspense>
          </Show>
        </Match>
        <Match when={active()==="Git"}>
          <Suspense fallback={<p>Reading Git status…</p>}><Git api={p.api} revision={view()!.revision} active={!!view()!.active}/></Suspense>
        </Match>
        <Match when={active()==="Source"}>
          <Panel title="Project source" tools={<button onClick={()=>{setSource(pretty(project()));p.api.drafts.delete(key+"-source")}}>Discard source edits</button>}>
            <label>Project JSON<textarea class="code-input" value={source()} spellcheck={false} rows={22} onInput={e=>{setSource(e.currentTarget.value);p.api.drafts.set(key+"-source",source());approve(undefined)}}/></label>
            <small>Review changes to apply valid source edits to the visual draft. The server checks duplicate keys.</small>
          </Panel>
        </Match>
        <Match when={active()==="Files"}>
          <Panel title="Portable project" tools={<button onClick={()=>download("service-project.json",project())}>Download draft</button>}>
            <p>Keep endpoint definitions in your repository. SQLite records and login credentials remain local.</p>
            <Show when={p.workspace.files} fallback={<code class="svc-command">antigem-mock ui --services --service-root projects</code>}>
              <div class="cluster"><label>Project folder<input value={slot()} onInput={e=>{setSlot(e.currentTarget.value);stage(undefined)}}/></label>
                <button disabled={busy()} onClick={()=>void work(openFile)}>Open folder</button>
                <button disabled={busy()} onClick={()=>void work(saveFile)}>{fileVersion()?.slot!==slot()?"Save as new project":save()?"Save reviewed files":"Review file changes"}</button>
              </div>
              <Show when={fileVersion()?.slot===slot()}><small>Saved revision {fileVersion()?.revision}</small></Show>
              <Show when={save()}><pre>{pretty(save()!.impact)}</pre></Show>
            </Show>
          </Panel>
        </Match>
      </Switch></Show>
    </section>
  </Show>
}
