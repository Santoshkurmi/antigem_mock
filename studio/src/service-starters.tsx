import {For,Show,createSignal,onMount} from "solid-js"
import type {Api} from "./api"
import {pretty,differences,type Json} from "./doc"
import {Panel} from "./sections"
import {Icon,type Glyph} from "./icons"
import {operation,type Dict,type Project,type Review,type Task,type View} from "./service-types"

type Card={id:string;title:string;detail:string;requires:string[];available:boolean;bytes:number}
type Guide={id:string;title:string;project:Project;tip:string;subject?:string;
  request:{id:string;service:string;path:string;method:string;account:string}
  test:{json:Json;status:number}
  collection:{id:string;binding?:string;service:string;steps:{id:string;status:number}[]}}
type Saved={name:string;slot:string}
type Props={api:Api;files:boolean;view:View;busy:()=>boolean;work:Task;issue:(text:string)=>void;
  install:(guide:Guide,folder?:{slot:string;revision:number})=>void;exit:()=>void;reference:()=>void}
const icons:Record<string,Glyph>={inventory:"files",shop:"keys",chat:"sessions",media:"models",saas:"agents",ledger:"overview",telemetry:"requests"}
const key="service-starter-progress"

export default function Starters(p:Props){
  const saved=p.api.drafts.get(key) as Saved|undefined
  const [cards,setCards]=createSignal<Card[]>([])
  const [guide,choose]=createSignal<Guide>()
  const [slot,setSlot]=createSignal(saved?.slot??"inventory")
  const [verified,pass]=createSignal(false)
  const [result,setResult]=createSignal("")
  const [done,setDone]=createSignal(false)
  const call=<T,>(action:string,args:Dict={})=>operation<T>(p.api,{action,...args})
  function remember(name:string,slot:string){
    setSlot(slot)
    p.api.drafts.set(key,{name,slot})
  }
  async function load(id:string,folder=id){
    const g=await call<Guide>("templates",{name:"starter_"+id})
    choose(g);remember(id,folder)
    pass(false);setDone(false);setResult("")
  }
  onMount(()=>void p.work(async()=>{
    const {starters}=await call<{starters:Card[]}>("templates",{name:"starters"})
    setCards(starters)
    const id=saved?.name??"inventory"
    if(starters.some(item=>item.id===id&&item.available))await load(id,saved?.slot??id)
  }))
  const live=()=>p.view.active?.id===guide()?.project.id
  async function preview(g:Guide){
    const {id,service,path,...fields}=g.request
    const sample={...fields,target:"/services/v1/"+service+path}
    const reply=await call<Review>("preview",{project:g.project,expected:p.view.revision,sample})
    const data=reply.response?.base64
    const json=data&&JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(data),c=>c.charCodeAt(0))))
    const ok=reply.decision?.status===g.test.status&&json&&differences(g.test.json,json).length===0
    pass(Boolean(ok))
    setResult((ok?"Example matched":"Unexpected response")+" · HTTP "+reply.decision?.status+"\n"+pretty(json))
  }
  async function folder(g:Guide,create:boolean){
    const name=slot()
    if(create)await call("project_create",{slot:name,starter:g.id})
    const file=await call<{project:Project;summary:{revision:number}}>("project_open",{slot:name})
    if(file.project.id!==g.project.id){
      p.issue("This folder belongs to another project. Open it in Files or choose a new name.");return
    }
    const checks=await call<{passed:boolean;summary:{revision:number}}>("project_validate",{slot:name})
    if(!checks.passed||checks.summary.revision!==file.summary.revision){
      p.issue("Saved checks failed or the folder changed. Inspect the files before using this project.");return
    }
    p.install({...g,project:file.project},{slot:name,revision:file.summary.revision})
  }
  async function run(g:Guide){
    setDone(false);setResult("")
    const expected=p.view.revision
    const current=await call<Review>("preview",{project:g.project,expected})
    if(!live()||Object.values(current.diff).some(items=>items.length)){
      p.issue("The active design differs from this starter. Review the live version before running a collection.");return
    }
    const collection=g.collection
    const batch:Dict={collection,environment:"local",expected}
    if(collection.binding){
      const binding=await call<{handle:string}>("client_collection_bind",{
        expected,alias:collection.binding,subject:g.subject,service:collection.service,ttl_seconds:60})
      batch.handle=binding.handle
    }
    try{
      const {id}=await call<{id:number}>("client_collection_run",{batch})
      for(let attempt=0;attempt<160;attempt++){
        const state=await call<{state:string;passed:boolean;results:unknown}>("client_collection_status",{id})
        if(state.state!=="running"){
          setDone(state.passed)
          setResult(state.passed?"Collection passed · "+collection.steps.length+" steps":"Check failed · "+pretty(state.results))
          return
        }
        await new Promise(resolve=>setTimeout(resolve,80))
      }
      await call("client_collection_cancel",{id})
      p.issue("Collection cancelled after the wait limit. Check its final state in API Client.")
    }finally{
      if(batch.handle)await call("client_collection_unbind",{handle:batch.handle})
    }
  }
  return <div class="stack">
    <div class="cluster"><b>Choose a starter project</b><span class="stretch"/>
      <button disabled={p.busy()} onClick={p.exit}>Leave guide</button></div>
    <div class="guide-grid">
      <For each={cards()}>{card=><button class="guide-option" disabled={!card.available||p.busy()} aria-pressed={card.id===guide()?.id}
        aria-label={card.title} onClick={()=>void p.work(()=>load(card.id))}>
        <span class="svc-emblem"><Icon name={icons[card.id]??"project"} size={19}/></span>
        <span><strong>{card.title}</strong><small>{card.detail}</small>
          <small>{card.available?card.requires.join(" + ")+" · "+Math.ceil(card.bytes/1024)+" KiB":"Requires a realtime build"}</small></span>
      </button>}</For>
    </div>
    <Show when={guide()}>{g=><div class="two">
      <Panel title={"1 · Try "+g().title}>
        <p>{g().tip}</p>
        <div class="cluster"><span class="svc-method" data-verb={g().request.method}>{g().request.method}</span>
          <code>/services/v1/{g().request.service}{g().request.path}</code></div>
        <details><summary>Example request and expected result</summary><pre>{pretty({request:g().request,expected:g().test})}</pre></details>
        <div class="cluster"><button class="primary" disabled={p.busy()} onClick={()=>void p.work(()=>preview(g()))}>Check example</button>
          <small>Preview only · no saved changes</small></div>
        <Show when={result()}><pre aria-live="polite">{result()}</pre></Show>
      </Panel>
      <Panel title="2 · Open your own copy">
        <Show when={p.files} fallback={<>
          <p>This session can open a draft. For reusable folders, start with an existing private directory.</p>
          <code class="svc-command">antigem-mock ui --services --service-root projects</code>
        </>}>
          <label>New or saved folder<input value={slot()} maxLength={64} disabled={p.busy()} onInput={e=>remember(g().id,e.currentTarget.value)}/></label>
          <small>Creates a new folder under your selected root. Existing folders are never replaced. Use Resume to reopen one.</small>
          <div class="cluster">
            <button disabled={p.busy()||!slot()||!verified()} class="primary" onClick={()=>void p.work(()=>folder(g(),true))}>Create starter folder</button>
            <button disabled={p.busy()||!slot()} onClick={()=>void p.work(()=>folder(g(),false))}>Resume saved folder</button>
          </div>
        </Show>
        <div class="cluster"><button disabled={p.busy()||!verified()} onClick={()=>p.install(g())}>Use as draft</button>
          <small>Undo returns to the previous draft before activation.</small></div>
        <p>Choose Review changes and Activate in Design. Return here to test your local copy.</p>
      </Panel>
      <Panel title="3 · Check your backend">
        <p>Run the bundled collection on an isolated copy. {g().subject?"Uses the local identity "+g().subject+" for this run.":""}</p>
        <div class="cluster"><For each={g().collection.steps}>{step=><span class="tag">{step.id} · {step.status}</span>}</For></div>
        <div class="cluster"><button disabled={p.busy()||!live()} onClick={()=>void p.work(()=>run(g()))}>Run starter collection</button>
          <button disabled={!done()||!live()||p.busy()} onClick={p.reference}>Open reference</button></div>
        <Show when={done()}><strong role="status">Checks passed. Generate the reference from the active revision.</strong></Show>
      </Panel>
      <Panel title="Storage and recovery">
        <p>Current mode · {p.view.storage}. On Linux, persistent rows live in your private ~/.antigem_mock directory. Temporary rows end with the process.</p>
        <p>For a saved project, restart with the same service root and <code>--service-project {slot()||"FOLDER"}</code> every time. An ad hoc activation uses a separate store.</p>
        <p>Use Files to inspect saved work. Leave guide keeps this selection for the current Studio session. No host accounts or cloud keys are required.</p>
      </Panel>
    </div>}</Show>
  </div>
}
