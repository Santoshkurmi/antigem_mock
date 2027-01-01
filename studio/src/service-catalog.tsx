import {For,Show,createSignal} from "solid-js"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Api} from "./api"
import type {Dict,Task} from "./service-types"

type Entry={action:string;tool:string;task:string;scope:string;introduced:string;trusted_only:boolean;approval:boolean;effect:string;example:Dict}
type Page={operations:Entry[];total:number;matched:number;next:number|null;host:string[]}

export function ServiceCatalog(p:{api:Api;work:Task;busy:()=>boolean}){
  const [query,setQuery]=createSignal(""),[task,setTask]=createSignal("")
  const [page,setPage]=createSignal<Page>(),[selected,select]=createSignal<Entry>()
  const [body,edit]=createSignal("{}"),[review,setReview]=createSignal<Dict>(),[output,setOutput]=createSignal("")
  const [identifier,setIdentifier]=createSignal("")
  const reset=()=>{setReview(undefined);setOutput("")}
  const clear=()=>{reset();select(undefined);setPage(undefined)}
  const search=(offset=0)=>void p.work(async()=>{
    clear()
    setPage(await p.api.post<Page>("service-operators",{command:"catalog",query:query(),task:task(),offset}))
  })
  function choose(row:Entry){
    reset()
    setIdentifier("")
    select(row)
    edit(pretty(row.example))
  }
  function prepare(row:Entry){
    reset()
    try{
      const fields=JSON.parse(body())
      if(!fields||typeof fields!=="object"||Array.isArray(fields)||"action" in fields||"command" in fields)throw Error()
      setReview({command:"owner",operation:{action:row.action,...fields},operation_id:identifier()||undefined})
    }catch{setOutput("Supply a JSON object with arguments only.")}
  }
  return <Panel title="Operation explorer">
    <p>Search Studio, CLI and MCP commands. Only run a reviewed operation with synthetic data. Results can include private session tickets.</p>
    <div class="svc-fields">
      <label>Find an operation<input disabled={p.busy()} value={query()} maxLength={80} onInput={e=>{clear();setQuery(e.currentTarget.value)}}/></label>
      <label>Task group<select disabled={p.busy()} value={task()} onChange={e=>{clear();setTask(e.currentTarget.value)}}>
        <option value="">All tasks</option><For each={["understand","design","test","operate","share"]}>{t=><option>{t}</option>}</For>
      </select></label>
    </div>
    <button disabled={p.busy()} onClick={()=>search()}>Search commands</button>
    <Show when={page()}>{result=><div class="stack">
      <p>{result().matched} of {result().total} operations · {result().host.length} separate host controls</p>
      <div class="cluster"><For each={result().operations}>{entry=>
        <button class="break" disabled={p.busy()} onClick={()=>choose(entry)}>{entry.action}</button>
      }</For></div>
      <Show when={result().next!==null}><button disabled={p.busy()} onClick={()=>search(result().next!)}>More commands</button></Show>
    </div>}</Show>
    <Show when={selected()}>{row=><div class="stack">
      <strong class="break">{row().tool} · {row().scope} · {row().introduced}</strong>
      <p>{row().effect} {row().trusted_only?"Host access only.":row().approval?"A delegate needs a separate host decision.":""}</p>
      <details><summary>Fields, limits and effects</summary><pre>{pretty(row())}</pre></details>
      <label>Operation arguments<textarea rows={6} disabled={p.busy()} value={body()} spellcheck={false}
        onInput={e=>{reset();edit(e.currentTarget.value)}}/></label>
      <label>Optional retry ID<input maxLength={64} disabled={p.busy()} value={identifier()} onInput={e=>{reset();setIdentifier(e.currentTarget.value)}}/></label>
      <button disabled={p.busy()} onClick={()=>prepare(row())}>Review operation</button>
      <Show when={review()}>{snapshot=><div class="stack">
        <p>Check the destination and every argument. Running as owner can change saved data.</p>
        <pre>{pretty(snapshot())}</pre>
        <div class="cluster"><button disabled={p.busy()} onClick={reset}>Cancel review</button>
        <button disabled={p.busy()} onClick={()=>void p.work(async()=>{
          const command=snapshot()
          setReview(undefined)
          setOutput(pretty(await p.api.post("service-operators",command)))
        })}>Run as owner</button></div>
      </div>}</Show>
      <Show when={output()}><pre aria-live="polite">{output()}</pre></Show>
    </div>}</Show>
  </Panel>
}
