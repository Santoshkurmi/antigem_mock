import {For,Index,Show,Match,Switch,createSignal,onMount,onCleanup,lazy,Suspense} from "solid-js"
import {type Context,Panel} from "./sections"
import {errorText,Failure,download,every} from "./api"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {type Dict,type View} from "./service-types"
import {type Draft} from "./client-request"
import {type Collection,type Outcome,type Step,Editor,Results,fromClient,role} from "./collection-editor"
const Exchange=lazy(()=>import("./collection-exchange"))
type Mode="Run"|"Edit"|"Source"|"Files"|"Exchange"
type Report={jobs:{id:number;state:string;collection:string;passed:boolean}[]}
type Validation={steps:number;rows:number;order:string[];request_overrides:Dict;sources:Dict[]}
type Saved={c:Collection;env:string}
export default function Collections(p:Context&{project:View;draft:Draft;onRequest:(d:Draft)=>void}){
  const key="collection-"+(p.project.active?.id??"new")
  const [definition,write]=createSignal<Collection>()
  const [mode,open]=createSignal<Mode>("Run")
  const [template,preset]=createSignal(p.project.active?.id==="buyer-store"?"shop":"inventory")
  const [index,choose]=createSignal(0)
  const [env,select]=createSignal("local")
  const [previous,saveEnv]=createSignal<Saved>()
  const [subject,actor]=createSignal("ada")
  const [handle,bind]=createSignal("")
  const [dataset,setData]=createSignal("[{}]")
  const [format,setFormat]=createSignal("JSON")
  const [source,edit]=createSignal("")
  const [slot,folder]=createSignal(p.project.active?.id??"shop")
  const [name,rename]=createSignal("")
  const [review,approve]=createSignal<{input:Dict;review:string;summary:{revision:number}}>()
  const [kept,keep]=createSignal(false)
  const [fork,copy]=createSignal("")
  const [version,pin]=createSignal("")
  const [pause,interrupt]=createSignal("")
  const [job,view]=createSignal<Outcome>()
  const [jobs,list]=createSignal<Report["jobs"]>([])
  const [selected,rows]=createSignal("1")
  const [compare,against]=createSignal(0)
  const [result,showComparison]=createSignal("")
  const [info,explain]=createSignal<Validation>()
  const [busy,lock]=createSignal(false)
  const [error,warn]=createSignal("")
  const [notice,say]=createSignal("")
  const [newId,newName]=createSignal("request2")
  const running=()=>["running","stopping"].includes(job()?.state??"")
  const c=()=>definition()!
  const call=<T,>(action:string,input:Dict={})=>p.api.post<T>("service-client",{action:"client_collection_"+action,...input})
  const files=<T,>(action:string,input:Dict={})=>p.api.post<T>("service-files",{action:"project_"+action,slot:slot(),...input})
  function issue(e:unknown){
    warn(e instanceof Failure?errorText(e):e instanceof SyntaxError?"Check your JSON syntax.":e instanceof Error?e.message:"The collection is unavailable.")
  }
  async function run(fn:()=>Promise<void>){
    if(busy())return
    lock(true);warn("");say("")
    try{await fn()}catch(e){issue(e)}finally{lock(false)}
  }
  function remember(value:Collection){
    p.api.drafts.set(key,{c:value,env:env()})
  }
  function update(value:Collection){
    write(value);edit(pretty(value));approve(undefined);explain(undefined);warn("");say("")
  }
  function tab(next:Mode){open(next);say("");warn("")}
  function apply(value:Collection,environment?:string){
    update(value)
    select(environment&&Object.hasOwn(value.environments,environment)?environment:Object.keys(value.environments)[0]!)
    choose(0);rename(value.id);view(undefined);against(0);showComparison("");interrupt("");rows("1");copy("");pin("")
    bind("");newName("request"+(value.steps.length+1));setFormat("JSON");setData("[{}]");remember(value)
  }
  const refresh=async()=>list((await call<Report>("list")).jobs)
  async function unbind(){
    const active=handle();bind("")
    if(active){
      try{await call("unbind",{handle:active})}catch(e){if(!(e instanceof Failure&&e.status===404))throw e}
      await refresh()
    }
  }
  async function load(){
    const example=await call<{collection:Collection}>("template",{name:template()})
    await unbind();apply(example.collection,"local");tab("Run")
  }
  function input(){
    return format()==="CSV"?{csv:dataset()}:{rows:JSON.parse(dataset())}
  }
  async function validate(){
    const value=await call<Validation>("validate",{collection:c(),environment:env(),...input()})
    explain(value);remember(c());say("Validated "+value.steps+" requests across "+value.rows+" data rows.")
  }
  async function checkDefinition(value:Collection){
    return (await call<{collection:Collection}>("export",{collection:value})).collection
  }
  async function switchEnv(environment:string){
    const prev={env:env(),c:c()}
    await unbind();saveEnv(prev);apply(c(),environment);say("Environment changed. Bind a fresh identity if required.")
  }
  function start(next:Outcome){
    view(next);showComparison("");open("Run")
  }
  async function launch(){
    await validate()
    const batch={collection:c(),environment:env(),...input(),expected:p.project.revision,handle:handle()||undefined,
      keep_runs:kept(),fork:fork()?{run:fork(),expected:version()}:undefined,interrupt_after:pause()||undefined}
    start(await call<Outcome>("run",{batch}));say("")
  }
  function command(op:string,extra:Dict={}){
    void run(async()=>{start(await call<Outcome>(op,{id:job()!.id,...extra}));await refresh()})
  }
  function append(fresh:boolean){
    void run(async()=>{
      const {service,request}=fromClient(p.draft)
      const step:Step={id:fresh?"first":newId(),status:request.method==="POST"?201:200,request}
      let v:Collection
      if(fresh){
        v={schema:"antigem.collection/v1",id:"requests",service,environments:{local:{}},start:step.id,steps:[step]}
      }else{
        if(c().service!==service)throw new Error("Choose a request from "+c().service+" or start a new collection.")
        const tail=c().steps.findLast(s=>!s.next&&!s.branch&&!["Setup","Teardown"].includes(role(c(),s.id)))
        if(!tail)throw new Error("Choose an insertion point in Source for this workflow.")
        v={...c(),steps:[...c().steps.map(s=>s.id===tail.id?{...s,next:step.id}:s),step]}
      }
      v=await checkDefinition(v)
      await unbind();apply(v,env());choose(v.steps.length-1);tab("Edit")
    })
  }
  async function read(){
    const row=await files<{value:Collection;revision:number}>("read",{kind:"collections",id:name()})
    const v=await checkDefinition(row.value);await unbind();apply(v);say("Opened collection at project version "+row.revision+".")
  }
  async function save(){
    const v=await checkDefinition(c())
    const current=review()
    if(current){
      const done=await files<{revision:number}>("save",{...current.input,reviewed:current.review})
      approve(undefined);say("Saved project version "+done.revision+".");remember(v);return
    }
    const tree=await files<{summary:{revision:number}}>("open")
    const input={expected:tree.summary.revision,changes:[{op:"put",kind:"collections",value:v}]}
    const plan=await files<{review:string;summary:{revision:number}}>("draft",input)
    approve({input,...plan})
  }
  let checking=false,disposed=false
  onMount(()=>void run(async()=>{
    const draft=p.api.drafts.get(key) as Saved|undefined
    if(draft)apply(draft.c,draft.env);else await load()
    await refresh()
  }))
  onCleanup(()=>{disposed=true})
  every(220,()=>{
    if(checking||busy()||!running())return
    const id=job()!.id;checking=true
    void call<Outcome>("status",{id}).then(async status=>{
      if(!disposed&&job()?.id===id){view(status);if(!running())await refresh()}
    }).catch(e=>{issue(e);view(undefined)}).finally(()=>checking=false)
  })
  return <div class="stack">
    <div class="cluster">
      <select aria-label="Collection template" class="stretch" value={template()} onChange={e=>preset(e.currentTarget.value)}>
        <option value="inventory">Inventory lookup</option><option value="shop">Buyer checkout</option>
      </select>
      <button disabled={running()||busy()} onClick={()=>void run(load)}>Load collection</button>
      <button disabled={running()||busy()} onClick={()=>append(true)}><Icon name="plus"/>New from HTTP</button>
      <button disabled={busy()||!definition()} onClick={()=>void run(async()=>download(c().id+".collection.json",await checkDefinition(c())))}><Icon name="download"/>Export collection</button>
    </div>
    <Show when={notice()}><p role="status" class="svc-notice">{notice()}</p></Show>
    <Show when={error()}><p role="alert" class="warning">{error()}</p></Show>
    <Show when={definition()}>
      <div class="client-collections">
        <Panel title={c().id} tools={<span class="tag">{c().steps.length} {c().steps.length===1?"request":"requests"}</span>}>
          <p>{c().description||"Local collection for "+c().service}</p>
          <div class="cluster"><code>{c().service}</code><For each={c().tags}>{t=><span class="count">{t}</span>}</For></div>
          <Index each={c().steps}>{(v,i)=><button class="svc-item" aria-pressed={mode()==="Edit"&&index()===i} onClick={()=>{choose(i);tab("Edit")}}>
            <span class="svc-method" data-verb={v().request.method}>{v().request.method}</span>
            <span class="stretch">{v().id}<small>{c().folders?.find(f=>f.id===v().folder)?.title??role(c(),v().id)} · {v().status}</small></span>
            <Icon name="right"/>
          </button>}</Index>
          <div class="cluster svc-base">
            <input class="stretch" aria-label="New request ID" value={newId()} onInput={e=>newName(e.currentTarget.value)}/>
            <button disabled={running()} onClick={()=>append(false)}>Append HTTP</button>
          </div>
        </Panel>
        <div class="stack">
          <div class="svc-switch"><For each={["Run","Edit","Source","Exchange","Files"] as Mode[]}>{v=>
            <button aria-pressed={mode()===v} onClick={()=>tab(v)}>{v}</button>}</For></div>
          <Switch>
            <Match when={mode()==="Run"}>
              <Panel title="Run collection" tools={<span class="tag">Revision {p.project.revision}</span>}>
                <Show when={!p.project.active?.services.some(s=>s.id===c().service)}>
                  <p class="banner">Activate {c().service==="shop"?"Buyer checkout":"the "+c().service+" service"} in API Studio first.</p>
                </Show>
                <div class="cluster">
                  <label class="stretch">Environment<select disabled={busy()||running()} value={env()} onChange={e=>{const v=e.currentTarget.value;void run(()=>switchEnv(v))}}>
                    <For each={Object.keys(c().environments)}>{s=><option>{s}</option>}</For>
                  </select></label>
                  <Show when={c().binding}>
                    <label class="stretch">Synthetic subject<input disabled={!!handle()||running()} value={subject()} onInput={e=>actor(e.currentTarget.value)}/></label>
                    <button class="client-align" disabled={busy()||running()} onClick={()=>void run(async()=>{
                      if(handle()){await unbind();say("Local binding revoked.")}
                      else{
                        const result=await call<{handle:string}>("bind",{expected:p.project.revision,alias:c().binding,service:c().service,subject:subject(),ttl_seconds:600})
                        bind(result.handle);say("Bound "+c().binding+" locally for ten minutes.")
                      }
                    })}><Icon name="keys"/>{handle()?"Revoke binding":"Bind "+c().binding}</button>
                  </Show>
                </div>
                <div class="cluster"><For each={Object.entries(c().environments[env()]??{})}>{([k,v])=><code class="tag">{k} = {v}</code>}</For>
                  <Show when={previous()}><button class="bare" disabled={busy()||running()} onClick={()=>void run(async()=>{
                    const old=previous()!;await unbind();apply(old.c,old.env);saveEnv(undefined);say("Previous environment restored without credentials.")
                  })}>Restore {previous()?.env}</button></Show>
                </div>
                <details class="svc-fold"><summary>Iteration data and recovery</summary>
                  <div class="stack">
                    <label>Dataset format<select value={format()} onChange={e=>{setFormat(e.currentTarget.value);setData(format()==="CSV"?"label\nfirst":"[{}]");explain(undefined)}}>
                      <option>JSON</option><option>CSV</option></select></label>
                    <label>Iteration data<textarea class="code-input" rows={4} value={dataset()} onInput={e=>{setData(e.currentTarget.value);explain(undefined)}}/></label>
                    <label>Simulate lost reply after<select value={pause()} onChange={e=>interrupt(e.currentTarget.value)}><option value="">No interruption</option>
                      <For each={c().steps}>{s=><option>{s.id}</option>}</For></select></label>
                    <label class="svc-check"><input type="checkbox" checked={kept()} onChange={e=>keep(e.currentTarget.checked)}/>Keep isolated database runs for inspection</label>
                    <div class="two"><label>Fork from run<input placeholder="Fresh seed" value={fork()} onInput={e=>copy(e.currentTarget.value)}/></label>
                      <label>Source data version<input value={version()} disabled={!fork()} onInput={e=>pin(e.currentTarget.value)}/></label></div>
                  </div>
                </details>
                <div class="cluster">
                  <button onClick={()=>void run(validate)} disabled={busy()||running()}>Validate collection</button>
                  <Show when={running()} fallback={<button class="primary" disabled={busy()||!p.project.active||!!c().binding&&!handle()} onClick={()=>void run(launch)}><Icon name="play"/>Run collection</button>}>
                    <button class="destructive" onClick={()=>command("cancel")}><Icon name="stop"/>Cancel run</button>
                  </Show>
                </div>
                <Show when={info()}><details><summary>Variable precedence and sources</summary><pre>{pretty(info())}</pre></details></Show>
              </Panel>
              <Show when={job()}>{v=><Panel title="Run results" tools={<button class="bare" onClick={()=>view(undefined)} disabled={running()}>Hide</button>}>
                <Results row={v()}/>
                <Show when={v().checkpoint}><div class="cluster">
                  <button class="primary" disabled={busy()} onClick={()=>command("resume",{checkpoint:v().checkpoint,reconcile:v().reconcile})}>{v().reconcile?"Verify receipt and continue":"Resume safely"}</button>
                  <button onClick={()=>command("cancel")}>Abandon</button></div></Show>
                <Show when={v().state==="done"}><div class="cluster">
                  <input class="narrow" aria-label="Rows to rerun" placeholder="1, 2" value={selected()} onInput={e=>rows(e.currentTarget.value)}/>
                  <button disabled={busy()} onClick={()=>command("rerun",{select:selected().split(",").map(n=>Number(n)-1)})}>Rerun rows</button>
                  <select class="stretch" aria-label="Compare with" value={compare()} onChange={e=>against(Number(e.currentTarget.value))}>
                    <option value="0">Compare with…</option>
                    <For each={jobs().filter(j=>j.id!==v().id&&j.state==="done")}>{j=><option value={j.id}>Run #{j.id}</option>}</For></select>
                  <button disabled={!compare()||busy()} onClick={()=>void run(async()=>{
                    const r=await call<{identical:boolean;first_difference:number}>("compare",{first:compare(),second:v().id})
                    showComparison(r.identical?"Same outcomes":"First difference at result "+(r.first_difference+1))
                  })}>Compare runs</button></div>
                  <Show when={result()}><p class="banner">{result()}</p></Show>
                </Show>
              </Panel>}</Show>
              <Show when={jobs().length}><div class="cluster">
                <small>Recent runs</small><For each={jobs().toReversed()}>{j=><button disabled={running()||busy()} onClick={()=>void run(async()=>start(await call<Outcome>("status",{id:j.id})))}>#{j.id} {j.collection}</button>}</For>
              </div></Show>
            </Match>
            <Match when={mode()==="Edit"}>
              <Panel title="Edit request">
                <Editor c={c()} index={index()} draft={p.draft} change={update} issue={warn} open={request=>{
                  void run(async()=>{remember(await checkDefinition(c()));p.onRequest(request)})
                }}/>
                <button class="primary" onClick={()=>void run(async()=>{remember(await checkDefinition(c()));say("Draft checked and retained in this Studio session.")})}>Check draft</button>
              </Panel>
            </Match>
            <Match when={mode()==="Source"}>
              <Panel title="Collection source">
                <p>Edit folders, tags, auth inheritance, variables, checks and branches. Apply changes before running or saving.</p>
                <textarea rows={19} class="code-input" spellcheck={false} aria-label="Collection JSON" value={source()} onInput={e=>edit(e.currentTarget.value)}/>
                <div class="cluster"><button onClick={()=>edit(pretty(c()))}>Discard source edits</button>
                  <button disabled={busy()||running()} class="primary" onClick={()=>void run(async()=>{
                    const value=await checkDefinition(JSON.parse(source()))
                    saveEnv({c:c(),env:env()});await unbind();apply(value,env());say("Source checked. No requests sent.")
                  })}>Apply collection</button></div>
              </Panel>
            </Match>
            <Match when={mode()==="Exchange"}>
              <Suspense fallback={<p>Loading conversion tools…</p>}>
                <Exchange api={p.api} c={c()} env={env()} running={running()} replace={async(v,environment)=>{
                  await unbind();apply(v,environment)
                }}/>
              </Suspense>
            </Match>
            <Match when={mode()==="Files"}>
              <Panel title="Portable collection">
                <label>Import checked JSON<input type="file" accept=".json" onChange={e=>{
                  const file=e.currentTarget.files?.[0]
                  if(file)void run(async()=>{
                    if(file.size>262144)throw new Error("Choose a collection under 256 KiB.")
                    const next=await checkDefinition(JSON.parse(await file.text()))
                    edit(pretty(next));tab("Source");say("Review the file, then apply it. Imported files never start a run.")
                  })
                }}/></label>
                <Show when={p.workspace.files} fallback={<p>Start Studio with a service root to save directly to a project. You can also export this definition to a file.</p>}>
                  <div class="two"><label>Project slot<input value={slot()} onInput={e=>{folder(e.currentTarget.value);approve(undefined)}}/></label>
                    <label>Collection to open<input value={name()} onInput={e=>rename(e.currentTarget.value)}/></label></div>
                  <p>Save {c().id} to <code>collections/{c().id}.json</code>. This updates the project on disk. The running service stays on its current revision.</p>
                  <Show when={review()}><pre>{pretty(review()!.summary)}</pre></Show>
                  <div class="cluster"><button disabled={busy()||running()} onClick={()=>void run(read)}>Open collection</button>
                    <button class="primary" disabled={busy()||running()} onClick={()=>void run(save)}>{review()?"Save collection":"Review save"}</button></div>
                </Show>
              </Panel>
            </Match>
          </Switch>
        </div>
      </div>
    </Show>
  </div>
}
