import {For,Show,createMemo,createSignal,onMount} from "solid-js"
import {type Api,artifact,errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Dict} from "./service-types"

export type Book={id:string;revision:number;project:string;source:string;generator:string;stale:boolean;operations:number;files:{format:string;bytes:number;sha256:string}[]}
export type ReferenceState={current?:Book;previous?:Book;staged?:Book;revision:number;source:string;generator:string}
type Chunk={offset:number;text:string;next:number|null;sha256:string}
type Operation={id:string;service:string;path:string;method:string;try:boolean;operation:string;effect:string;example:unknown;parameters:Dict[];identity:unknown;rules:Dict;retry:string}
type Index={operations:Operation[];events:Dict[];services:Dict[];losses:string[]}
const files:Record<string,[string,string,string]>={
  html:["Offline HTML","reference.html","text/html"],
  markdown:["Markdown","reference.md","text/markdown"],
  pdf:["Printable PDF","reference.pdf","application/pdf"],
  openapi:["OpenAPI","openapi.json","application/json"],
  asyncapi:["AsyncAPI","asyncapi.json","application/json"],
  schema:["JSON Schema","schema.json","application/json"],
  index:["Reference index","reference.json","application/json"]
}

export async function readPages(api:Api,action:string,id:string,format:string){
  let offset:number|null=0,text=""
  while(offset!==null){
    const part:Chunk=await api.post<Chunk>("services",{action,id,format,offset})
    if(part.offset!==offset||part.next!==null&&part.next<=offset||text.length>524288)throw new Error("Invalid document page")
    text+=part.text
    offset=part.next
  }
  return text
}

export default function Reference(p:{api:Api;revision:number}){
  const [status,update]=createSignal<ReferenceState>()
  const [index,show]=createSignal<Index>()
  const [selected,choose]=createSignal<Operation>()
  const [query,search]=createSignal("")
  const [busy,lock]=createSignal(false)
  const [issue,warn]=createSignal("")
  const [body,edit]=createSignal("")
  const [identifier,setId]=createSignal("")
  const [filters,setFilters]=createSignal("")
  const [etag,setTag]=createSignal("")
  const [result,display]=createSignal<Dict>()
  const book=()=>status()?.current
  const stale=()=>book()?.stale||book()?.revision!==p.revision
  const filtered=createMemo(()=>index()?.operations.filter(op=>JSON.stringify(op).toLowerCase().includes(query().toLowerCase().trim()))??[])
  function select(op?:Operation){
    choose(op);display(undefined);edit(op?.example==null?"":pretty(op.example));setId("");setFilters("");setTag("")
  }
  async function work(job:()=>Promise<void>){
    if(busy())return
    lock(true);warn("")
    try{await job()}catch(e){warn(e instanceof SyntaxError?"Check your example JSON.":errorText(e))}
    finally{lock(false)}
  }
  function change(op="status",id?:string){
    void work(async()=>{
      const next=await p.api.post<ReferenceState>("services",{action:"reference_"+op,...(op==="status"?{}:{expected:p.revision,id})})
      update(next);show(undefined);select();search("")
      if(next.current){
        const v=JSON.parse(await readPages(p.api,"reference_read",next.current.id,"index")) as Index
        show(v);select(v.operations[0])
      }
    })
  }
  onMount(()=>change())
  function attempt(op:Operation){
    display(undefined)
    void work(async()=>{
      const request={operation:op.id,id:identifier()||undefined,query:filters()||undefined,if_match:etag()||undefined,
        body:body()?JSON.parse(body()):undefined}
      display(await p.api.post<Dict>("services",{action:"reference_try",expected:p.revision,id:book()!.id,request}))
    })
  }
  return <div class="stack">
    <Panel title="API reference" tools={<button disabled={busy()} onClick={()=>change()}>Check revision</button>}>
      <p>Generate from the active design. Saved examples omit records, credentials and request history.</p>
      <Show when={issue()}><p class="warning" role="alert">{issue()}</p></Show>
      <div class="cluster">
        <button disabled={busy()||!status()} onClick={()=>change("prepare")}>Generate reference</button>
        <Show when={status()?.previous}>{b=><button disabled={busy()} onClick={()=>change("restore",b().id)}>Restore reference r{b().revision}</button>}</Show>
      </div>
      <Show when={status()?.staged}>{s=><div class="stack">
        <strong role="status">Ready to review · {s().operations} operations · revision {s().revision}</strong>
        <details><summary>Review source and file digests</summary><pre>{pretty(s())}</pre></details>
        <div class="cluster">
          <button class="primary" disabled={busy()||s().stale} onClick={()=>change("commit",s().id)}>Use reference</button>
          <button disabled={busy()} onClick={()=>change("cancel",s().id)}>Discard generation</button>
        </div>
      </div>}</Show>
      <Show when={book()}>{b=><>
        <b>{b().project} · reference r{b().revision} · {b().generator}</b>
        <Show when={stale()}><p role="alert" class="warning">Stale reference. Refresh the project and generate from the current design before trying a request.</p></Show>
        <div class="cluster"><For each={Object.entries(files)}>{([key,[label,name,mime]])=>
          <button disabled={busy()} onClick={()=>void work(async()=>artifact(name,mime,await readPages(p.api,"reference_read",b().id,key)))}>{label}</button>
        }</For></div>
      </>}</Show>
    </Panel>
    <Show when={index()}>{v=><>
      <div class="svc-grid">
        <Panel title="Operations">
          <label>Search operations<input type="search" value={query()} onInput={e=>{search(e.currentTarget.value);select(filtered()[0])}}/></label>
          <For each={filtered()} fallback={<small>No matching operations.</small>}>{op=>
            <button class="svc-item" aria-pressed={op===selected()} onClick={()=>select(op)}>
              <span class="svc-method" data-verb={op.method}>{op.method}</span><code>{op.id}</code>
            </button>
          }</For>
        </Panel>
        <Show when={selected()} keyed>{op=><div class="stack">
          <Panel title="Operation reference">
            <code class="svc-command">{op.method} {op.path}</code>
            <p>{op.effect} {op.retry}</p>
            <details><summary>Fields, rules and errors</summary><pre>{pretty(op)}</pre></details>
          </Panel>
          <Panel title="Try in a fork">
            <Show when={op.try} fallback={<p>This operation needs its own protocol, identity or workflow client.</p>}>
              <small>Each request uses a new in-memory copy of the seed data. Changes are rolled back.</small>
              <Show when={op.path.includes("{id}")}><label>Record ID<input value={identifier()} onInput={e=>setId(e.currentTarget.value)}/></label></Show>
              <Show when={op.operation==="list"}><label>Query string<input value={filters()} onInput={e=>setFilters(e.currentTarget.value)}/></label></Show>
              <Show when={op.parameters.some(v=>v.name==="If-Match")}><label>If-Match<input value={etag()} onInput={e=>setTag(e.currentTarget.value)}/></label></Show>
              <Show when={op.example!=null}><label>Example body<textarea rows="6" value={body()} onInput={e=>edit(e.currentTarget.value)}/></label></Show>
              <button class="primary" disabled={busy()||stale()} onClick={()=>attempt(op)}>Try request</button>
              <Show when={result()}><b role="status">Rolled back</b><pre>{pretty(result())}</pre></Show>
            </Show>
          </Panel>
        </div>}</Show>
      </div>
      <Panel title="Services and events">
        <For each={[...v().services,...v().events]}>{item=><details><summary>{String(item.id)}</summary><pre>{pretty(item)}</pre></details>}</For>
        <details><summary>Export limits</summary><For each={v().losses}>{line=><p>{line}</p>}</For></details>
      </Panel>
    </>}</Show>
  </div>
}
