import {createSignal,For,onMount,Show} from "solid-js"
import {errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {ClientProps,EditorProps} from "./protocols"
import type {Dict} from "./service-types"

type Schema={journey_read?:boolean;fields:string[];example:string;added:string[];removed:string[]}
const catalogue="query Mugs($first: Int!) { products(first: $first, maxPrice: 500) { nodes { id name price } total endCursor } }"
const purchase='mutation Purchase($key: String!) { purchase(id: "p1", quantity: 1, key: $key) { id totalCents items { quantity product { name } } } }'
const watch='subscription Stock { productChanged(id: "p1") { id stock } }'

function Fields(p:{schema:Schema}){
  const [match,search]=createSignal("")
  return <div class="stack">
    <label>Filter fields<input type="search" value={match()} onInput={e=>search(e.currentTarget.value)}/></label>
    <For each={p.schema.fields.filter(f=>f.toLowerCase().includes(match().toLowerCase()))} fallback={<small>No matching fields</small>}>{v=>
      <code class="svc-command">{v}</code>
    }</For>
  </div>
}

export function Editor(p:EditorProps){
  const config=()=>p.service.config!
  const [result,show]=createSignal<Schema>()
  const [loading,busy]=createSignal(false)
  function update(sdl:string){
    show();p.change({...config(),sdl})
  }
  async function compare(){
    try{
      busy(true)
      const v=config()
      const data=await p.api.post<Schema>("service-graphql",{action:"graphql_inspect",service:p.service.id,expected:p.revision,config:v})
      if(config()===v){show(data);p.issue("")}
    }catch(e){p.issue(errorText(e))}
    finally{busy(false)}
  }
  async function load(file?:File){
    if(!file)return
    if(file.size>16384){p.issue("Choose a schema no larger than 16 KiB.");return}
    try{update(new TextDecoder("utf-8",{fatal:true}).decode(await file.arrayBuffer()))}
    catch{p.issue("Choose a local UTF-8 schema.")}
  }
  return <Panel title="GraphQL schema" tools={<span class="tag">Shop · {String(config().source)}</span>}>
    <p>Import a local schema or edit the shop fields here. The review checks resolver compatibility before activation.</p>
    <label>Local schema file<input type="file" accept=".graphql,.graphqls,.gql,.txt" onChange={e=>void load(e.currentTarget.files?.[0])}/></label>
    <label>Schema definition<textarea rows="12" value={String(config().sdl)} onChange={e=>update(e.currentTarget.value)}/></label>
    <div class="cluster">
      <button disabled={loading()} onClick={()=>void compare()}>Compare schema</button>
      <button onClick={p.open}>Open GraphQL client</button>
    </div>
    <Show when={result()}>{r=><>
      <b>{r().added.length} added · {r().removed.length} removed</b>
      <For each={r().removed}>{v=><code class="svc-command">Removed {v}</code>}</For>
      <For each={r().added}>{v=><code class="svc-command">Added {v}</code>}</For>
      <Fields schema={r()}/>
    </>}</Show>
  </Panel>
}

function same(a:unknown,b:unknown):boolean{
  if(a===b)return true
  if(!a||!b||typeof a!=="object"||typeof b!=="object"||Array.isArray(a)!==Array.isArray(b))return false
  const keys=Object.keys(a)
  return keys.length===Object.keys(b).length&&keys.every(k=>Object.hasOwn(b,k)&&same((a as Dict)[k],(b as Dict)[k]))
}

export default function GraphClient(p:ClientProps){
  const services=()=>p.project.active?.services.filter(v=>v.kind==="graphql")??[]
  const [service,choose]=createSignal(services()[0]!.id)
  const [key,selectKey]=createSignal(1)
  const [run,setRun]=createSignal("buyer1"),[actor,setActor]=createSignal("ada")
  const [query,setQuery]=createSignal(catalogue)
  const [vars,setVars]=createSignal(pretty({first:1}))
  const [name,setName]=createSignal("")
  const [result,setResult]=createSignal<Dict>()
  const [check,setCheck]=createSignal("")
  const [expected,setExpected]=createSignal("")
  const [schema,setSchema]=createSignal<Schema>()
  const [busy,lock]=createSignal(false),[issue,setIssue]=createSignal("")
  const clear=()=>{setCheck("");setResult();setIssue("")}
  const example=(doc:string,values:Dict={})=>{clear();setName("");setExpected("");setQuery(doc);setVars(pretty(values))}
  async function load(){
    lock(true)
    try{
      const {schemas}=await p.api.post<{schemas:(Schema&{service:string})[]}>("service-graphql",{action:"graphql_status"})
      const current=schemas.find(v=>v.service===service())
      setSchema(current)
      if(current)example(current.example)
    }catch(e){setIssue(errorText(e))}
    finally{lock(false)}
  }
  onMount(()=>void load())
  async function execute(){
    lock(true);clear()
    try{
      const test=expected().trim()?JSON.parse(expected()):undefined
      const request={query:query(),variables:JSON.parse(vars()||"{}"),operationName:name()||undefined}
      const scope=schema()?.journey_read?{run:run(),actor:actor()}:{}
      const data=await p.api.post<Dict>("service-graphql",{action:"graphql_run",service:service(),expected:p.project.revision,key_id:key(),request,...scope})
      setResult(data)
      if(test!==undefined)setCheck(same(test,data)?"Response matched":"Response check failed")
    }catch(e){setIssue(e instanceof SyntaxError?"Check the variables and expected JSON.":errorText(e))}
    finally{lock(false)}
  }
  return <div class="two">
    <div class="stack">
      <Panel title="Operation editor">
        <div class="two">
          <label>GraphQL service<select disabled={busy()} onChange={e=>{choose(e.currentTarget.value);clear();void load()}}>
            <For each={services()}>{v=><option>{v.id}</option>}</For>
          </select></label>
          <label>Service key ID<input type="number" min="1" disabled={busy()} value={key()} onInput={e=>{selectKey(e.currentTarget.valueAsNumber);clear()}}/></label>
        </div>
        <code class="svc-command">POST /services/v1/{service()}/graphql</code>
        <fieldset class="svc-unset" disabled={busy()}>
          <Show when={!schema()?.journey_read} fallback={<>
            <p>Read the committed receipt for this journey. Use the matching service key, run and actor.</p>
            <div class="two">
              <label>Receipt run<input value={run()} onInput={e=>{setRun(e.currentTarget.value);clear()}}/></label>
              <label>Receipt actor<input value={actor()} onInput={e=>{setActor(e.currentTarget.value);clear()}}/></label>
            </div>
            <button onClick={()=>example(schema()!.example)}>Purchase receipt</button>
          </>}>
          <div class="cluster">
            <button onClick={()=>example(catalogue,{first:1})}>Product page</button>
            <button onClick={()=>example(purchase,{key:"demo_one"})}>Purchase example</button>
            <button onClick={()=>example(watch)}>Stock subscription</button>
          </div>
          </Show>
          <label>Operation name<input placeholder="Optional for one operation" value={name()} onInput={e=>{setName(e.currentTarget.value);clear()}}/></label>
          <label>GraphQL operation<textarea rows="6" value={query()} onInput={e=>{setQuery(e.currentTarget.value);clear()}}/></label>
          <label>Variables<textarea rows="4" value={vars()} onInput={e=>{setVars(e.currentTarget.value);clear()}}/></label>
          <Show when={!schema()?.journey_read}><p>Running a mutation changes the local shop. The subscription example previews one event. Use the data endpoint with text/event-stream for updates.</p></Show>
          <button class="primary" onClick={()=>void execute()}>Run operation</button>
        </fieldset>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
      <Panel title="Response test">
        <button disabled={busy()||!result()} onClick={()=>{setExpected(pretty(result()));setCheck("")}}>Generate test from response</button>
        <label>Expected response<textarea rows="6" disabled={busy()} value={expected()} onInput={e=>{setExpected(e.currentTarget.value);setCheck("")}}/></label>
        <Show when={check()}><strong role="status">{check()}</strong></Show>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="GraphQL response"><Show when={result()} fallback={<p>Run an operation to see its data and field errors.</p>}><pre>{pretty(result())}</pre></Show></Panel>
      <Panel title="Schema explorer"><Show when={schema()}>{s=><Fields schema={s()}/>}</Show></Panel>
    </div>
  </div>
}
