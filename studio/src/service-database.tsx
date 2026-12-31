import {For,Show,createMemo,createSignal,onMount} from "solid-js"
import {download,type Api} from "./api"
import {pretty} from "./doc"
import {Icon} from "./icons"
import {Panel} from "./sections"
import type {Dict,Task,View} from "./service-types"
import "./service-database.css"

type Field={type?:string;enum?:string[];minimum?:number;maximum?:number}
type Table={path?:string;schema:{properties:Record<string,Field>;required?:string[];type:string;additionalProperties:boolean};
  hidden?:string[];indexes?:string[];computed?:Record<string,Dict>;unique?:string[];foreign?:Record<string,string>;cascade?:string[];disabled?:string[]}
type Model={version?:number;mount:string;collections:Record<string,Table>;seeds?:Record<string,Record<string,Dict[]>>}
type Summary={counts:Record<string,number>;version:string;mode:string;events:number;receipts:number;assets:number;jobs:Record<string,{kind:string;state:string;due:number}>;schema_version:number}
type List={total:number;data:Dict[];next?:string;aggregate?:number}
type Answer={status:number;body:Dict;etag?:string}
type Action={action:string;request:Dict;reviewed?:string;expected:number}
type Review={applied:boolean;destructive?:boolean;review:string;export?:Dict;details?:Dict}
type Props={api:Api;view:View;work:Task;say:(v:string)=>void;issue:(v:string)=>void;updated:()=>Promise<void>;start:()=>void}
const keys=(v?:object)=>Object.keys(v??{})
function display(v:unknown){
  if(v===undefined)return "—"
  if(typeof v==="object")return JSON.stringify(v)
  return String(v)
}
function parseField(v:string,kind?:string){
  if(kind==="boolean")return v==="true"
  if(kind==="integer"||kind==="number"){
    const n=Number(v)
    if(!Number.isFinite(n))throw SyntaxError()
    return n
  }
  if(kind==="array"||kind==="object")return JSON.parse(v)
  return v
}
export default function Database(p:Props){
  const services=()=>p.view.active?.services.filter(s=>s.database)??[]
  const [service,choose]=createSignal(services()[0]?.id??"")
  const model=()=>services().find(s=>s.id===service())?.database as Model|undefined
  const [name,table]=createSignal(keys(model()?.collections)[0]??"")
  const [tenant,setTenant]=createSignal("default")
  const [run,setRun]=createSignal("main")
  const [actor,setActor]=createSignal("default")
  const [subject,setSubject]=createSignal("")
  const [page,tab]=createSignal("Rows")
  const [status,summary]=createSignal<Summary>()
  const [list,rows]=createSignal<List>()
  const [filter,search]=createSignal("")
  const [current,setCurrent]=createSignal<Dict>()
  const [tag,etag]=createSignal<string>()
  const [editId,edit]=createSignal<string>()
  const [draft,setDraft]=createSignal<Model>(structuredClone(model()??{mount:"api",collections:{}}))
  const [edits,steps]=createSignal<Dict[]>([])
  const [newName,setName]=createSignal("")
  const [column,setColumn]=createSignal("")
  const [kind,setKind]=createSignal("string")
  const [ref,link]=createSignal("")
  const [unique,setUnique]=createSignal(false)
  const [index,setIndex]=createSignal(false)
  const [cascade,setCascade]=createSignal(false)
  const [formula,calc]=createSignal("")
  const [args,operands]=createSignal("")
  const [required,requireField]=createSignal(false)
  const [initial,setInitial]=createSignal("")
  const [migration,setMigration]=createSignal("")
  const [batch,setBatch]=createSignal("[]")
  const [mapping,setMapping]=createSignal("{}")
  const [selected,select]=createSignal<string[]>([])
  const [label,key]=createSignal("before")
  const [target,destination]=createSignal("copy")
  const [job,setJob]=createSignal("job1")
  const [task,setTask]=createSignal("invoice")
  const [review,stage]=createSignal<{title:string;action:Action;details:unknown;danger:boolean}>()
  const [comparison,compare]=createSignal<Dict>()
  const [bulkMode,setBulkMode]=createSignal("Mapped import")
  const currentTable=createMemo(()=>model()?.collections[name()])
  const fields=()=>keys(currentTable()?.schema.properties).filter(k=>!currentTable()?.hidden?.includes(k))
  const columns=()=>["id",...fields()]
  const editable=()=>fields().filter(k=>!currentTable()?.computed?.[k])
  const readOnly=()=>p.view.storage==="readonly"
  const scope=()=>({service:service(),tenant:tenant(),run:run()})
  const url=()=>"/"+model()?.mount+"/"+(currentTable()?.path??name())
  const state=()=>({actor:actor(),...scope(),...(subject()?{subject:subject()}:{})})
  const send=<T,>(v:unknown)=>p.api.post<T>("services",v)
  const action=(type:string,fields:Dict):Action=>({action:type,expected:p.view.revision,request:fields})
  function invalidate(){
    stage(undefined);setCurrent(undefined);rows(undefined);select([]);summary(undefined);compare(undefined)
  }
  async function load(cursor?:string){
    if(!model())return
    stage(undefined);select([]);setCurrent(undefined)
    const current=await send<Summary>({action:"data_status",...scope()})
    summary(current)
    if(!currentTable()){rows(undefined);return}
    const query=[filter().replace(/^\?/,""),cursor?"cursor="+cursor:""].filter(Boolean).join("&")
    const next=await send<Answer>(action("data_call",{...state(),method:"GET",path:url()+(query?"?"+query:""),preview:true}))
    rows(next.body as List)
  }
  onMount(()=>void p.work(()=>load()))
  function resetSchema(){
    const copy=structuredClone(model()!)
    copy.version=(copy.version??1)+1
    setDraft(copy);steps([]);setMigration(pretty(copy));stage(undefined)
  }
  function go(next:string){
    stage(undefined);tab(next)
    if(next==="Schema")resetSchema()
    if(next==="Rows"&&!currentTable()){table(keys(model()?.collections)[0]??"");void p.work(()=>load())}
  }
  async function row(id?:string){
    stage(undefined)
    if(!id){setCurrent({});etag(undefined);edit(undefined);return}
    const v=await send<Answer>(action("data_call",{...state(),method:"GET",path:url()+"/"+id,preview:true}))
    setCurrent(v.body);etag(v.etag);edit(id)
  }
  async function previewRow(method:string){
    const request:Dict={...state(),method,path:method==="POST"?url():url()+"/"+editId()}
    if(method!=="DELETE")request.body=Object.fromEntries(Object.entries(current()??{}).filter(([k])=>k==="id"||editable().includes(k)))
    if(tag())request.if_match=tag()
    const command=action("data_call",request)
    const result=await send<Answer>({...command,request:{...request,preview:true}})
    stage({title:method+" "+request.path,action:command,details:result,danger:method==="DELETE"})
  }
  function setField(field:string,v:string){
    const value={...current()}
    if(v==="")delete value[field]
    else try{value[field]=parseField(v,currentTable()?.schema.properties[field]?.type)}catch{p.issue("Check the nested value for "+field);return}
    stage(undefined);setCurrent(value)
  }
  async function prepare(title:string,command:Action){
    stage(undefined)
    const plan=await send<Review>(command)
    stage({title,action:{...command,reviewed:plan.review},details:plan,danger:!!plan.destructive})
  }
  function taskRequest(task:Dict,type="data_maintain"){
    return action(type,{...scope(),version:status()?.version,task})
  }
  async function execute(){
    const proposed=review()
    if(!proposed)return
    const result=await send<Review>(proposed.action)
    stage(undefined)
    if(result.export){
      download("synthetic-seed.json",result.export)
      p.say("Reviewed seed prepared for download.");return
    }
    if(proposed.action.action==="data_migrate"){
      await p.updated()
      if(!currentTable())table(keys(model()?.collections)[0]??"")
      resetSchema()
    }
    await load()
    p.say("Applied "+proposed.title+".")
  }
  function simple(command:string){
    const request={...scope(),expected:status()?.version,command,
      ...(["snapshot","drop_snapshot"].includes(command)||command==="fork"&&label()?{snapshot:label()}:{}),
      ...(command==="fork"?{target:target()}:{})}
    stage({title:command,action:action("data_manage",request),details:{...request,before:status()?.counts},danger:["reset","drop_snapshot"].includes(command)})
  }
  function schemaUpdate(change:(next:Model)=>void){
    const next=structuredClone(draft())
    change(next);setDraft(next);stage(undefined);setMigration(pretty(next))
  }
  function addTable(){
    if(!valid(newName())||draft().collections[newName()]){p.issue("Use a unique collection name.");return}
    schemaUpdate(m=>{m.collections[newName()]={schema:{type:"object",properties:{},additionalProperties:false}}})
    table(newName());setName("")
  }
  function valid(name:string){return /^[A-Za-z][A-Za-z0-9_-]{0,47}$/.test(name)&&!["id","constructor","prototype"].includes(name)}
  function addField(){
    const field=column(),definition=draft().collections[name()]
    if(!definition||!valid(field)||definition.schema.properties[field]){p.issue("Use a new field name.");return}
    if(required()&&!initial()&&!formula()){p.issue("Choose a value for existing rows.");return}
    let fallback:unknown
    try{if(initial())fallback=parseField(initial(),kind())}catch{p.issue("Check the existing-row value.");return}
    schemaUpdate(model=>{
      const table=model.collections[name()]!
      table.schema.properties[field]={type:kind()}
      if(required())table.schema.required=[...table.schema.required??[],field]
      if(index())table.indexes=[...table.indexes??[],field]
      if(unique())table.unique=[...table.unique??[],field]
      if(ref()){
        table.foreign={...table.foreign,[field]:ref()}
        if(cascade())table.cascade=[...table.cascade??[],field]
      }
      if(formula())table.computed={...table.computed,[field]:{op:formula(),fields:args().split(",").map(s=>s.trim()).filter(Boolean)}}
      if(fallback!==undefined){
        for(const seed of Object.values(model.seeds??{}))for(const item of seed[name()]??[])item[field]=fallback
        steps(e=>[...e,{op:"add",table:name(),field,value:fallback}])
      }
    })
    setColumn("");setInitial("")
  }
  function chooseTable(id:string){
    table(id);search("");stage(undefined);setCurrent(undefined)
    if(page()!=="Schema"){rows(undefined);void p.work(()=>load())}
  }
  const names=()=>keys(page()==="Schema"?draft().collections:model()?.collections)
  async function upload(file:File){
    if(!editId()||file.size>49152){p.issue("Select a saved row and a synthetic file up to 48 KiB.");return}
    const bytes=new Uint8Array(await file.arrayBuffer())
    const hash=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",bytes))).map(v=>v.toString(16).padStart(2,"0")).join("")
    await prepare("Attach file",taskRequest({op:"attach",name:label(),table:name(),row:editId(),
      mime:file.type||"application/octet-stream",sha256:hash,base64:btoa(String.fromCharCode(...bytes))}))
  }
  return <Show when={model()} fallback={<Panel title="No live database"><p>Use the Persistent shop template, review the generated resources and activate the service.</p><button class="primary" onClick={p.start}>Load shop draft</button></Panel>}>
    <section class="db stack">
      <div class="svc-strip">
        <div class="cluster"><span class="svc-emblem"><Icon name="models" size={21}/></span><div><b>Database Studio</b><small>{status()?.mode??p.view.storage} · schema v{status()?.schema_version??1} · {status()?.version??"Loading"}</small></div></div>
        <div class="cluster">
          <Show when={services().length>1}><label>Database service<select value={service()} onChange={e=>{choose(e.currentTarget.value);invalidate();table(keys(model()?.collections)[0]??"");void p.work(()=>load())}}><For each={services()}>{s=><option>{s.id}</option>}</For></select></label></Show>
          <label>Tenant<input value={tenant()} onInput={e=>{setTenant(e.currentTarget.value);invalidate()}}/></label>
          <label>Run<input value={run()} onInput={e=>{setRun(e.currentTarget.value);invalidate()}}/></label>
          <button onClick={()=>void p.work(()=>load())}>Reload data</button>
        </div>
      </div>
      <div class="svc-grid">
        <div class="stack">
          <Panel title="Collections">
            <For each={names()}>{id=><button class="svc-item" aria-pressed={name()===id} onClick={()=>chooseTable(id)}>
              <Icon name="grid" size={16}/><b>{id}</b><span class="stretch"/><span class="tag">{status()?.counts[id]??0}</span>
            </button>}</For>
            <Show when={!readOnly()}><button onClick={()=>go("Schema")}>Edit schema</button></Show>
          </Panel>
          <Panel title="Run activity">
            <For each={["events","receipts","assets"] as const}>{id=><div class="pair"><span>{id}</span><b>{status()?.[id]??0}</b></div>}</For>
            <details><summary>Actor and subject</summary>
              <label>Actor<input value={actor()} onInput={e=>{setActor(e.currentTarget.value);invalidate()}}/></label>
              <label>Subject<input value={subject()} onInput={e=>{setSubject(e.currentTarget.value);invalidate()}}/></label>
            </details>
          </Panel>
        </div>
        <div class="stack">
          <div class="svc-switch"><For each={["Rows","Schema","Import","Recovery","Jobs"]}>{section=>
            <button aria-pressed={section===page()} onClick={()=>go(section)}>{section}</button>}</For>
          </div>
          <Show when={review()}>{item=><Panel title={"Review · "+item().title}>
            <Show when={item().danger}><p class="warning">This action removes or replaces saved data. Check the selected run.</p></Show>
            <pre>{pretty(item().details)}</pre><div class="cluster">
              <button class="primary" onClick={()=>void p.work(execute)}>Confirm action</button>
              <button onClick={()=>stage(undefined)}>Cancel review</button>
            </div>
          </Panel>}</Show>
          <Show when={page()==="Rows"}>
            <Panel title={name()} tools={<button class="primary" disabled={readOnly()||!status()} onClick={()=>void p.work(()=>row())}>+ Add row</button>}>
              <div class="db-query"><input aria-label="Query parameters" placeholder="filter[price][lte]=500&sort=price" value={filter()} onInput={e=>search(e.currentTarget.value)} onKeyDown={e=>{if(e.key==="Enter")void p.work(()=>load())}}/>
                <button onClick={()=>void p.work(()=>load())}>Apply query</button></div>
              <Show when={list()}>{result=><>
                <div class="db-table" tabindex="0" role="region" aria-label="Saved rows"><table><thead><tr><th aria-label="Select row"/><For each={columns()}>{key=><th>{key}</th>}</For></tr></thead>
                  <tbody><For each={result().data}>{record=><tr classList={{current:record.id===editId()}}>
                    <td><input aria-label={"Select "+record.id} type="checkbox" checked={selected().includes(String(record.id))}
                      onChange={e=>select(ids=>e.currentTarget.checked?[...ids,String(record.id)]:ids.filter(id=>id!==record.id))}/></td>
                    <For each={columns()}>{field=><td><Show when={field==="id"} fallback={display(record[field])}>
                      <button class="bare" onClick={()=>void p.work(()=>row(String(record.id)))}>{String(record.id)}</button>
                    </Show></td>}</For>
                  </tr>}</For></tbody></table></div>
                <div class="cluster"><small>{result().total} matching rows</small>
                  <Show when={result().aggregate!==null}><span class="tag">Aggregate {result().aggregate}</span></Show>
                  <span class="stretch"/><button disabled={!selected().length} onClick={()=>void p.work(()=>prepare("Export selected seed",taskRequest({op:"seed",selected:{[name()]:selected()}},"data_export")))}>Export selected ({selected().length})</button>
                  <Show when={result().next}><button onClick={()=>void p.work(()=>load(result().next))}>Next page</button></Show>
                </div>
              </>}</Show>
            </Panel>
            <Show when={current()}>
              <Panel title={editId()?"Record "+editId():"New record"}>
                <div class="db-edit"><For each={editId()?editable():["id",...editable()]}>{field=>
                  <label>{field}<input disabled={readOnly()} value={current()?.[field]===undefined?"":display(current()?.[field])}
                    placeholder={field==="id"?"Generated if blank":currentTable()?.schema.properties[field]?.type}
                    onChange={e=>setField(field,e.currentTarget.value)}/></label>
                }</For></div>
                <details><summary>Nested document</summary><pre>{pretty(current())}</pre></details>
                <Show when={!readOnly()}><div class="cluster">
                  <button class="primary" onClick={()=>void p.work(()=>previewRow(editId()?"PATCH":"POST"))}>Preview row</button>
                  <Show when={editId()}><button onClick={()=>void p.work(()=>previewRow("DELETE"))}>Delete row</button></Show>
                  <button onClick={()=>setCurrent(undefined)}>Close record</button>
                </div>
                <Show when={editId()}><details><summary>Link a private attachment</summary>
                  <label>Attachment ID<input value={label()} onInput={e=>key(e.currentTarget.value)}/></label>
                  <label>Small synthetic attachment<input type="file" onChange={e=>{const file=e.currentTarget.files?.[0];if(file)void p.work(()=>upload(file))}}/></label>
                </details></Show></Show>
              </Panel>
            </Show>
          </Show>
          <Show when={page()==="Schema"}>
            <Panel title={"Schema version "+draft().version}>
              <p>Review changes across all tenant runs and snapshots before applying a migration.</p>
              <fieldset class="svc-unset stack" disabled={readOnly()}>
                <div class="db-query"><label>New collection<input value={newName()} onInput={e=>setName(e.currentTarget.value)}/></label>
                <button onClick={addTable}>Add collection</button></div>
                <Show when={draft().collections[name()]}>{schema=><>
                  <div class="db-table"><table><thead><tr><th>Field</th><th>Type</th><th>Constraints</th></tr></thead>
                    <tbody><For each={keys(schema().schema.properties)}>{field=><tr>
                      <td>{field}</td><td>{schema().schema.properties[field]?.type??"value"}</td>
                      <td>{[schema().indexes?.includes(field)&&"index",schema().unique?.includes(field)&&"unique",
                        schema().computed?.[field]&&"computed",schema().schema.required?.includes(field)&&"required",
                        schema().foreign?.[field]&&"→ "+schema().foreign?.[field]].filter(Boolean).join(" · ")||"—"}</td>
                    </tr>}</For></tbody>
                  </table></div>
                  <div class="db-edit">
                    <label>New field<input value={column()} onInput={e=>setColumn(e.currentTarget.value)}/></label>
                    <label>Value type<select value={kind()} onChange={e=>setKind(e.currentTarget.value)}>
                      <For each={["string","integer","number","boolean","object","array"]}>{v=><option>{v}</option>}</For>
                    </select></label>
                    <label>References<select value={ref()} onChange={e=>link(e.currentTarget.value)}><option value="">No relationship</option>
                      <For each={names()}>{v=><option>{v}</option>}</For>
                    </select></label>
                    <label>Existing rows<input placeholder="Optional initial value" value={initial()} onInput={e=>setInitial(e.currentTarget.value)}/></label>
                    <label>Compute<select value={formula()} onChange={e=>calc(e.currentTarget.value)}><option value="">Manual value</option>
                      <For each={["identifier","sum","multiply","join","count"]}>{v=><option>{v}</option>}</For>
                    </select></label>
                    <label>Source fields<input value={args()} placeholder="price, stock" onInput={e=>operands(e.currentTarget.value)}/></label>
                  </div>
                  <div class="cluster">
                    <label class="svc-check"><input type="checkbox" checked={required()} onChange={e=>requireField(e.currentTarget.checked)}/>Required</label>
                    <label class="svc-check"><input type="checkbox" checked={index()} onChange={e=>setIndex(e.currentTarget.checked)}/>Index</label>
                    <label class="svc-check"><input type="checkbox" checked={unique()} onChange={e=>setUnique(e.currentTarget.checked)}/>Unique</label>
                    <label class="svc-check"><input type="checkbox" disabled={!ref()} checked={cascade()} onChange={e=>setCascade(e.currentTarget.checked)}/>Cascade delete</label>
                    <button onClick={addField}>Add field to draft</button>
                  </div>
                </>}</Show>
                <details><summary>Migration source</summary>
                  <label>Next database JSON<textarea rows={14} class="code-input" value={migration()} onInput={e=>{setMigration(e.currentTarget.value);stage(undefined)}}/></label>
                  <label>Migration steps<textarea class="code-input" rows={5} value={pretty(edits())} onChange={e=>{try{const v=JSON.parse(e.currentTarget.value);if(!Array.isArray(v))throw Error();steps(v);stage(undefined)}catch{p.issue("Expected an array of edits.")}}}/></label>
                </details>
                <div class="cluster"><button class="primary" onClick={()=>void p.work(()=>prepare("Migrate database",action("data_migrate",{service:service(),database:JSON.parse(migration()),edits:edits()})))}>Review migration</button>
                  <button onClick={resetSchema}>Reset schema draft</button></div>
              </fieldset>
            </Panel>
          </Show>
          <Show when={page()==="Import"}>
            <Panel title="Bulk edits">
              <label>Operation<select value={bulkMode()} onChange={e=>{setBulkMode(e.currentTarget.value);stage(undefined)}}><option>Mapped import</option><option>Transaction batch</option></select></label>
              <p>Use a JSON array of synthetic rows or a batch of create, replace, patch and delete operations.</p>
              <label>Input rows<textarea rows={9} class="code-input" value={batch()} onInput={e=>{setBatch(e.currentTarget.value);stage(undefined)}}/></label>
              <Show when={bulkMode()==="Mapped import"}><label>Column mapping<textarea rows={3} class="code-input" value={mapping()} onInput={e=>{setMapping(e.currentTarget.value);stage(undefined)}}/></label></Show>
              <button disabled={readOnly()||!status()} onClick={()=>void p.work(async()=>{
                const data=JSON.parse(batch())
                if(bulkMode()==="Mapped import")await prepare("Import into "+name(),taskRequest({op:"import",collection:name(),rows:data,mapping:JSON.parse(mapping())}))
                else{
                  const cmd=action("data_call",{...state(),path:"/"+model()?.mount+"/_batch",method:"POST",body:data})
                  const preview=await send<Answer>({...cmd,request:{...cmd.request,preview:true}})
                  stage({title:"Apply batch",action:cmd,details:preview,danger:true})
                }
              })}>Review bulk changes</button>
            </Panel>
          </Show>
          <Show when={page()==="Recovery"}>
            <Panel title="Backups and snapshots">
              <p>Private backups include rows, jobs, receipts and linked files. Restore always uses a new run. Git exports use selected synthetic rows only.</p>
              <div class="db-edit">
                <label>Backup or snapshot name<input value={label()} onInput={e=>{key(e.currentTarget.value);stage(undefined)}}/></label>
                <label>New run<input value={target()} onInput={e=>{destination(e.currentTarget.value);stage(undefined)}}/></label>
              </div>
              <fieldset class="svc-unset cluster" disabled={!status()||readOnly()}>
                <button onClick={()=>void p.work(()=>prepare("Create private backup",taskRequest({op:"backup",name:label()})))}>Back up run</button>
                <button onClick={()=>void p.work(()=>prepare("Restore into "+target(),taskRequest({op:"restore",name:label(),target:target()})))}>Restore copy</button>
                <button onClick={()=>simple("snapshot")}>Snapshot</button>
                <button onClick={()=>simple("fork")}>Fork snapshot</button>
                <button onClick={()=>simple("drop_snapshot")}>Remove snapshot</button>
              </fieldset>
              <button disabled={!status()} onClick={()=>void p.work(async()=>{compare(await send<Dict>(taskRequest({op:"compare",snapshot:label()})))})}>Compare snapshot</button>
              <Show when={comparison()}><pre>{pretty(comparison())}</pre></Show>
            </Panel>
            <Panel title="Retention">
              <p>Reset recreates the seed. Purge leaves an empty run. Neither affects other tenants.</p>
              <fieldset class="svc-unset cluster" disabled={!status()||readOnly()}>
                <button onClick={()=>void p.work(()=>prepare("Keep 25 events and remove finished jobs",taskRequest({op:"retain",events:25,finished_jobs:true})))}>Prune history</button>
                <button onClick={()=>simple("reset")}>Reset run</button>
                <button onClick={()=>void p.work(()=>prepare("Purge "+run(),taskRequest({op:"purge"})))}>Purge run</button>
              </fieldset>
            </Panel>
          </Show>
          <Show when={page()==="Jobs"}>
            <Panel title="Durable jobs">
              <p>Simulated jobs can wait, start, complete or be cancelled. Interrupted work needs reconciliation.</p>
              <div class="db-edit"><label>Job ID<input value={job()} onInput={e=>setJob(e.currentTarget.value)}/></label>
                <label>Kind<input value={task()} onInput={e=>setTask(e.currentTarget.value)}/></label></div>
              <button disabled={!status()||readOnly()} onClick={()=>void p.work(()=>prepare("Queue job",taskRequest({op:"job",id:job(),kind:task(),delay_ms:0})))}>Queue job</button>
              <For each={Object.entries(status()?.jobs??{})} fallback={<p>No jobs for this run.</p>}>{([id,v])=>
                <div class="cluster line"><b>{id}</b><span>{v.kind}</span><span class="tag">{v.state}</span>
                  <Show when={!readOnly()&&!["complete","cancelled"].includes(v.state)}>
                    <For each={v.state==="pending"?["running","cancelled"]:["complete","cancelled"]}>{next=>
                      <button onClick={()=>void p.work(()=>prepare(id+" → "+next,taskRequest({op:"transition",id,state:next})))}>{next}</button>}</For>
                  </Show></div>
              }</For>
            </Panel>
          </Show>
        </div>
      </div>
    </section>
  </Show>
}
