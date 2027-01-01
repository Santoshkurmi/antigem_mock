import {For,Show,createSignal,onMount} from "solid-js"
import {type Api,artifact,errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Dict} from "./service-types"
import {readPages,type Book} from "./service-pages"

type Version=Book&{reference:string;annotations:number}
type Desk={current?:Version;previous?:Version;staged?:Version}
const formats:Record<string,[string,string,string]>={
  guide:["Implementation guide","implementation.md","text/markdown"],
  bundle:["Application contract","contract.json","application/json"],
  types:["TypeScript types","operations.ts","text/plain"],
  collection:["Portable requests","requests.json","application/json"],
  client:["Sample client","client.mjs","text/plain"],
  tests:["Contract checks","contract.mjs","text/plain"],
  impact:["Change impact","impact.json","application/json"],
  notes:["Reviewer notes","notes.json","application/json"],
  mapping:["Simulator map","simulator.json","application/json"],
  manifest:["File digests","manifest.json","application/json"]
}

export default function Handoff(p:{api:Api;book:Book;ids:string[];revision:number}){
  const [state,update]=createSignal<Desk>()
  const [notes,revise]=createSignal<Record<string,string>>({})
  const [impact,setImpact]=createSignal<Dict>()
  const [chosen,choose]=createSignal(p.ids[0]??"")
  const [issue,warn]=createSignal("")
  const [busy,lock]=createSignal(false)
  const current=()=>state()?.current
  async function work(job:()=>Promise<void>){
    if(busy())return
    lock(true);warn("")
    try{await job()}catch(e){warn(errorText(e))}
    finally{lock(false)}
  }
  const read=(id:string,format:string)=>readPages(p.api,"handoff_read",id,format)
  function change(op="status",id?:string){
    void work(async()=>{
      const common=op==="status"?{}:{expected:p.revision,id}
      const args=op==="prepare"?{reference:p.book.id,base:current()?.id,notes:Object.fromEntries(Object.entries(notes()).filter(([k])=>p.ids.includes(k)))}:{}
      const next=await p.api.post<Desk>("services",{action:"handoff_"+op,...common,...args})
      update(next)
      if(op!=="prepare"){
        revise(next.current?JSON.parse(await read(next.current.id,"notes")):{})
        setImpact(next.current?JSON.parse(await read(next.current.id,"impact")):undefined)
      }
    })
  }
  onMount(()=>change())
  return <Panel title="Developer handoff" tools={<span class="tag">From r{p.book.revision}</span>}>
    <p>Package the public contract, types and tests. Keep the simulator map separate when handing off to an application team.</p>
    <Show when={issue()}><p role="alert" class="warning">{issue()}</p></Show>
    <fieldset class="svc-unset stack" disabled={busy()}>
      <Show when={chosen()}>
        <label>Annotate operation<select value={chosen()} onChange={e=>choose(e.currentTarget.value)}><For each={p.ids}>{id=><option>{id}</option>}</For></select></label>
        <label>Implementation note<input maxlength="512" value={notes()[chosen()]??""} onInput={e=>revise({...notes(),[chosen()]:e.currentTarget.value})}/></label>
      </Show>
      <div class="cluster">
        <button disabled={!state()||p.book.stale||p.revision!==p.book.revision} onClick={()=>change("prepare")}>Prepare handoff</button>
        <button onClick={()=>change()}>Reload handoff</button>
        <Show when={state()?.previous}>{v=><button onClick={()=>change("restore",v().id)}>Restore earlier handoff</button>}</Show>
      </div>
      <Show when={state()?.staged}>{v=><>
        <strong role="status">Handoff ready · {v().operations} operations · {v().annotations} {v().annotations===1?"note":"notes"}</strong>
        <details><summary>Inspect bundle digests</summary><pre>{pretty(v())}</pre></details>
        <div class="cluster">
          <button class="primary" disabled={v().stale} onClick={()=>change("commit",v().id)}>Use handoff</button>
          <button onClick={()=>change("cancel",v().id)}>Cancel handoff</button>
        </div>
      </>}</Show>
      <Show when={current()}>{b=><>
        <strong>Selected handoff · revision {b().revision} · {b().id.slice(0,10)}</strong>
        <Show when={b().stale||b().reference!==p.book.id}><p class="warning" role="alert">Stale handoff. Rebuild from the selected reference.</p></Show>
        <details><summary>Dependencies and retests</summary><pre>{pretty(impact())}</pre></details>
        <div class="cluster"><For each={Object.entries(formats)}>{([key,[title,name,type]])=>
          <button onClick={()=>void work(async()=>artifact(name,type,await read(b().id,key)))}>{title}</button>
        }</For></div>
      </>}</Show>
    </fieldset>
  </Panel>
}
