import {For,Show,createMemo,createSignal,onMount} from "solid-js"
import {Context,Panel} from "./sections"
import {download,errorText,every} from "./api"
import {pretty} from "./doc"

type Format="json"|"array"|"ndjson"|"sse"|"binary"|"length"
type Route={id:string;method:string;path:string;auth:string;query:string[];extract:Record<string,string>
  response:{status:number;headers:Record<string,string>;framing:Format;event?:string;repeat:number;records:unknown[]}
  rule?:{model:string;prompt:string};extension?:{digest:string;input:string}}
type Routes={schema:"antigem.routes/v1";routes:Route[]}
type View={revision:number;document:Routes|null;extensions:boolean;rollback:boolean;approved:string[];quarantined:string[]}
type Draft={raw:string;expected:number;index:number;source:boolean}
type Review={review:string;document:Routes}
type Module={abi:string;capabilities:string[];base64:string}
type Inspection={digest:string;bytes:number;fuel:number;memory_bytes:number;deadline_ms:number}
const saved="custom-routes"
const formats:Format[]=["json","sse","ndjson","array","length","binary"]
const methods=["GET","POST","PUT","PATCH","DELETE"]
const blank=(n:number):Route=>({id:"route"+n,method:"GET",path:"/sample"+n,auth:"shop",query:[],extract:{},
  response:{status:200,headers:{},framing:"json",records:[{ok:true}],repeat:1}})
const empty=():Routes=>({schema:"antigem.routes/v1",routes:[]})

export default function Custom(p:Context){
  const [view,setView]=createSignal<View>()
  const [draft,setDraft]=createSignal<Draft|undefined>(p.api.drafts.get(saved) as Draft|undefined)
  const [review,setReview]=createSignal<Review>()
  const [notice,say]=createSignal("")
  const [issue,warn]=createSignal("")
  const [busy,wait]=createSignal(false)
  const [file,stage]=createSignal<{module:Module;info:Inspection}>()
  const [accepted,acknowledge]=createSignal(false)
  const [auth,setAuth]=createSignal("shop")
  const [importing,showImport]=createSignal(false)
  const [source,changeSource]=createSignal("")
  const revision=()=>view()?.revision??0
  const changed=()=>!!draft()&&draft()?.expected!==revision()
  const current=createMemo(()=>{
    const d=draft()
    if(!d||d.source)return
    return JSON.parse(d.raw) as Routes
  })
  const selected=()=>current()?.routes[draft()?.index??0]
  const remember=(d?:Draft)=>{
    setDraft(d);setReview(undefined);warn("");say("")
    if(d)p.api.drafts.set(saved,d);else p.api.drafts.delete(saved)
  }
  function edit(document:Routes,index=0,expected=revision()){
    remember({raw:pretty(document),index,expected,source:false})
  }
  function patch(delta:Partial<Route>){
    const d=draft(),v=current()
    if(d&&v)edit({...v,routes:v.routes.map((r,i)=>i===d.index?{...r,...delta}:r)},d.index,d.expected)
  }
  function response(delta:Partial<Route["response"]>){
    const r=selected()
    if(r)patch({response:{...r.response,...delta}})
  }
  async function refresh(){
    try{
      const next=await p.api.read<View>("custom")
      if(next.revision>=revision())setView(next)
    }catch(e){warn(errorText(e))}
  }
  onMount(()=>void refresh())
  every(3000,()=>{if(!busy())void refresh()})
  async function work(fn:()=>Promise<void>){
    if(busy())return
    wait(true);warn("");say("")
    try{await fn()}catch(e){warn(errorText(e))}
    finally{await refresh();wait(false)}
  }
  async function inspect(d:Draft){
    const result=await p.api.post<Review>("custom",'{"action":"preview","expected":'+d.expected+',"document":'+d.raw+'}')
    if(draft()!==d)return
    edit(result.document,Math.min(d.index,Math.max(0,result.document.routes.length-1)),d.expected)
    setReview(result)
  }
  async function activate(d:Draft,r:Review){
    const next=await p.api.post<View>("custom",{action:"activate",document:r.document,reviewed:r.review,expected:d.expected})
    remember();setView(next);say("Routes active at revision "+next.revision)
  }
  async function importSpec(){
    const expected=revision()
    const next=await p.api.post<Routes>("custom",'{"action":"import","auth":'+JSON.stringify(auth())+',"document":'+source()+'}')
    edit(next,0,expected);showImport(false);changeSource("")
  }
  async function inspectModule(f:File){
    stage(undefined);acknowledge(false)
    if(f.size>16384){warn("Module exceeds 16 KiB.");return}
    const module={abi:"map-i32/v1",capabilities:["map_i32"],base64:btoa(String.fromCharCode(...new Uint8Array(await f.arrayBuffer())))}
    const info=await p.api.post<Inspection>("custom",{action:"inspect",module})
    stage({module,info})
  }
  return <div class="stack">
    <Panel title="Local endpoints" tools={<button onClick={()=>void refresh()}>Refresh routes</button>}>
      <div class="cluster"><span class="badge">Revision {revision()}</span><code class="break">{p.workspace.service}/custom/v1</code></div>
      <p>Issue a test key with only the custom scope and the route’s key label. Requests stay on this service.</p>
      <For each={view()?.document?.routes} fallback={<small>No active routes</small>}>{r=>
        <div class="cluster line"><span class="tag">{r.method}</span><code class="break">{r.path}</code><span>{r.response.status} · {r.response.framing}</span><small>Key label {r.auth}</small></div>
      }</For>
      <Show when={view()&&!draft()&&!importing()}>
        <div class="cluster">
          <button class="primary" disabled={busy()} onClick={()=>edit(view()?.document??{...empty(),routes:[blank(1)]})}>{view()?.document?"Edit routes":"New route"}</button>
          <button disabled={busy()} onClick={()=>void work(async()=>{
            const expected=revision()
            edit(await p.api.post<Routes>("custom",{action:"example"}),0,expected)
          })}>Load order example</button>
          <button disabled={busy()} onClick={()=>showImport(true)}>Import OpenAPI</button>
          <Show when={view()?.document}><button onClick={()=>download("custom-routes.json",view()?.document)}>Download routes</button></Show>
          <Show when={view()?.rollback}><button disabled={busy()} onClick={()=>void work(async()=>{
            setView(await p.api.post<View>("custom",{action:"rollback",expected:revision()}))
            say("Restored the previous routes")
          })}>Restore prior revision</button></Show>
        </div>
      </Show>
      <Show when={notice()}><b role="status">{notice()}</b></Show>
      <Show when={issue()}><p role="alert" class="warning">{issue()}. Check the document before retrying.</p></Show>
    </Panel>
    <Show when={importing()}><Panel title="Import inline examples">
      <p>OpenAPI 3.0.3 or 3.1.0 JSON. Only inline application/json examples are accepted. Conversion creates a draft.</p>
      <label>Imported key label<input value={auth()} onInput={e=>setAuth(e.currentTarget.value)}/></label>
      <label>OpenAPI JSON<textarea class="code-input" rows={10} spellcheck={false} value={source()} onInput={e=>changeSource(e.currentTarget.value)}/></label>
      <div class="cluster"><button disabled={busy()} onClick={()=>void work(importSpec)}>Convert to draft</button><button onClick={()=>showImport(false)}>Close import</button></div>
    </Panel></Show>
    <Show when={draft()}>{d=><Panel title={"Route draft · revision "+d().expected}>
      <Show when={changed()}><p class="warning" role="alert">Another owner changed the active revision. Your draft is preserved.</p></Show>
      <Show when={current()}>{doc=><>
        <div class="cluster">
          <For each={doc().routes}>{(r,i)=><button aria-pressed={i()===d().index} onClick={()=>remember({...d(),index:i()})}>{r.id}</button>}</For>
          <button disabled={busy()||doc().routes.length>=32} onClick={()=>edit({...doc(),routes:[...doc().routes,blank(doc().routes.length+1)]},doc().routes.length,d().expected)}>Add route</button>
        </div>
        <Show when={selected()}>{r=><>
          <div class="formgrid">
            <label>Route ID<input value={r().id} onInput={e=>patch({id:e.currentTarget.value})}/></label>
            <label>Required key label<input value={r().auth} onInput={e=>patch({auth:e.currentTarget.value})}/></label>
            <label>HTTP method<select value={r().method} onChange={e=>patch({method:e.currentTarget.value})}><For each={methods}>{m=><option>{m}</option>}</For></select></label>
            <label>Relative path<input value={r().path} onInput={e=>patch({path:e.currentTarget.value})}/></label>
            <label>Response status<input type="number" min="200" max="599" value={r().response.status} onInput={e=>response({status:e.currentTarget.valueAsNumber})}/></label>
            <label>Response format<select value={r().response.framing} onChange={e=>{
              const framing=e.currentTarget.value as Format
              response({framing,event:framing==="sse"?"update":undefined})
            }}><For each={formats}>{f=><option>{f}</option>}</For></select></label>
            <Show when={r().response.framing==="sse"}><label>Event name<input value={r().response.event} onInput={e=>response({event:e.currentTarget.value})}/></label></Show>
            <label>Repeat records<input type="number" min="1" max="128" value={r().response.repeat} onInput={e=>response({repeat:e.currentTarget.valueAsNumber})}/></label>
          </div>
          <p>Place each path parameter in braces. Edit the JSON for required query names, extraction, headers, rules, extension bindings and response records.</p>
          <button class="destructive" disabled={busy()} onClick={()=>edit({...doc(),routes:doc().routes.filter((_,i)=>i!==d().index)},0,d().expected)}>Remove selected route</button>
        </>}</Show>
      </>}</Show>
      <label>Route document<textarea class="code-input" rows={15} disabled={busy()} spellcheck={false} value={d().raw}
        onInput={e=>remember({...d(),source:true,raw:e.currentTarget.value})}/></label>
      <Show when={d().source}><small>Review the JSON to return to the form. Duplicate fields are rejected.</small></Show>
      <Show when={review()}>{r=><div class="stack tight">
        <b>{r().document.routes.length} routes reviewed</b><code class="break">{r().review}</code>
        <p>Applying replaces the entire active route list. Check the key labels and response bodies above.</p>
      </div>}</Show>
      <div class="cluster">
        <button disabled={busy()||changed()} onClick={()=>void work(()=>inspect(d()))}>Review routes</button>
        <button class="primary" disabled={busy()||changed()||!review()} onClick={()=>void work(()=>activate(d(),review()!))}>Apply routes</button>
        <button disabled={busy()} onClick={()=>remember()}>Discard route draft</button>
      </div>
    </Panel>}</Show>
    <Show when={view()?.extensions} fallback={<small>Extensions are unavailable in this build. Declarative routes still work.</small>}>
      <Panel title="Optional integer mapper">
        <p>Only review trusted WebAssembly fixtures. A module receives one integer and can return one integer. Approval applies to its exact digest.</p>
        <label>Inspect module<input type="file" accept=".wasm" disabled={busy()} onChange={e=>{
          const f=e.currentTarget.files?.[0];e.currentTarget.value=""
          if(f)void work(()=>inspectModule(f))
        }}/></label>
        <Show when={file()}>{f=><>
          <code class="break">{f().info.digest}</code>
          <small>{f().info.bytes} bytes · {f().info.memory_bytes} memory bytes · {f().info.fuel} fuel · {f().info.deadline_ms} ms</small>
          <label class="check"><input type="checkbox" checked={accepted()} onChange={e=>acknowledge(e.currentTarget.checked)}/>I reviewed this module and its digest</label>
          <button disabled={busy()||!accepted()} onClick={()=>void work(async()=>{
            await p.api.post("custom",{action:"approve",module:f().module,reviewed:f().info.digest})
            stage(undefined);acknowledge(false);say("Module approved")
          })}>Approve module</button>
        </>}</Show>
        <For each={view()?.approved}>{id=><div class="cluster">
          <code class="break">{id}</code>
          <Show when={!view()?.quarantined.includes(id)} fallback={<span class="warning">Quarantined</span>}>
            <button disabled={busy()} onClick={()=>void work(async()=>{await p.api.post("custom",{action:"quarantine",digest:id})})}>Quarantine module</button>
          </Show>
        </div>}</For>
      </Panel>
    </Show>
  </div>
}
