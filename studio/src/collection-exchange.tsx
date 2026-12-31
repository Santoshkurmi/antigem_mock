import {For,Show,createSignal,onCleanup} from "solid-js"
import {type Api,Failure,download,errorText,label} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import {Icon} from "./icons"
import {type Dict} from "./service-types"
import {type Collection} from "./collection-editor"

type Report={fields:{field:string;category:string;reason:string}[];scripts_enabled:boolean;schema_sha256:string}
type Stage={id:number;state:string;total:number;converted:number;report:Report;review?:string;draft?:Collection;
  changes:{path:string;op:string;from:unknown;to:unknown}[]}
type Result={format:string;output:Dict;report:Report}
function Fields(p:{report:Report}){
  return <div class="stack">
    <div class="cluster"><b>Conversion report</b><span class="tag">Scripts inactive</span></div>
    <div class="client-outcomes">
      <For each={p.report.fields}>{item=><div class="client-record">
        <div class="stack"><code>{item.field}</code><small>{label(item.reason).replace(":"," · ")}</small></div>
        <b class="badge" classList={{"svc-bad":item.category==="rejected"||item.category==="lossy"}}>{label(item.category)}</b>
      </div>}</For>
    </div>
  </div>
}
export default function Exchange(p:{api:Api;c:Collection;env:string;replace:(v:Collection,env?:string)=>Promise<void>;running:boolean}){
  const [direction,setDirection]=createSignal("Import")
  const [format,pick]=createSignal("postman")
  const [text,input]=createSignal("")
  const [extra,data]=createSignal("")
  const [id,identify]=createSignal(p.c.id)
  const [service,choose]=createSignal(p.c.service)
  const [environment,select]=createSignal(p.env)
  const [binding,alias]=createSignal("")
  const [request,step]=createSignal(p.c.start)
  const [stage,update]=createSignal<Stage>()
  const [result,output]=createSignal<Result>()
  const [original,show]=createSignal("")
  const [busy,lock]=createSignal(false)
  const [problem,issue]=createSignal("")
  const [notice,say]=createSignal("")
  const frozen=()=>["review","staged"].includes(stage()?.state??"")
  const call=<T,>(name:string,args:Dict={})=>p.api.post<T>("service-client",{action:"client_exchange_"+name,...args})
  function change(value:string){
    pick(value);input("");data("");output(undefined);issue("");show("");say("")
  }
  async function work(fn:()=>Promise<void>){
    if(busy())return
    lock(true);issue("");say("")
    try{await fn()}catch(e){issue(e instanceof Failure?errorText(e):e instanceof SyntaxError?"Invalid parameter JSON.":e instanceof Error?e.message:"Conversion failed.")}
    finally{lock(false)}
  }
  onCleanup(()=>{if(frozen())void call("cancel",{id:stage()!.id}).catch(()=>{})})
  async function begin(){
    const formatName=format()
    const spec:Dict={format:formatName,text:text(),id:formatName==="environment"?p.c.id:id(),
      service:formatName==="environment"?p.c.service:service(),environment_id:environment()}
    if(extra()){
      if(formatName==="postman")spec.environment=extra()
      if(formatName==="curl")spec.stdin_base64=extra()
      if(formatName==="openapi")spec.values=JSON.parse(extra())
    }
    if(binding()&&formatName==="postman")spec.binding=binding()
    show("");output(undefined)
    const change=await call<Stage>("begin",{input:spec,current:p.c})
    update(change)
    if(change.total===1)await convert(1)
  }
  async function convert(count:number){
    const result=await call<Stage>("step",{id:stage()!.id,count})
    update(result)
    if(result.state==="rejected")issue("Conversion rejected. The current collection is unchanged.")
  }
  async function adopt(){
    const old=stage()!
    const accepted=await call<Stage>("accept",{id:old.id,current:p.c,reviewed:old.review})
    await p.replace(accepted.draft!,environment())
    update(accepted);step(accepted.draft!.start)
    say("Draft imported. The active service and saved project are unchanged.")
  }
  async function undo(){
    const previous=await call<{source:{format:string;text:string;environment?:string;stdin_base64?:string;values:Dict;id:string;service:string;environment_id:string;binding?:string}}>("source",{id:stage()!.id})
    const back=await call<Stage>("rollback",{id:stage()!.id,current:p.c})
    await p.replace(back.draft!)
    const old=previous.source
    pick(old.format);input(old.text);identify(old.id);choose(old.service);select(old.environment_id??"local");alias(old.binding??"")
    data(old.environment??old.stdin_base64??(old.format==="openapi"?pretty(old.values):""))
    update(undefined);step(back.draft!.start)
    say("Restored the previous collection. The input text is still available.")
  }
  async function file(file?:File){
    if(!file)return
    if(file.size>131072)throw new Error("Choose a source file under 128 KiB.")
    input(await file.text())
  }
  async function generate(){
    output(await call<Result>("export",{format:format(),collection:p.c,environment:p.env,request_id:format()==="curl"?request():undefined}))
  }
  return <Panel title="Exchange" tools={<span class="tag">Offline conversion</span>}>
    <div class="svc-switch"><For each={["Import","Export"]}>{name=>
      <button disabled={busy()||frozen()} aria-pressed={direction()===name} onClick={()=>{setDirection(name);change("postman")}}>{name}</button>}</For></div>
    <Show when={problem()}><p role="alert" class="warning">{problem()}</p></Show>
    <Show when={notice()}><p role="status" class="svc-notice">{notice()}</p></Show>
    <label>Exchange format<select disabled={busy()||frozen()} value={format()} onChange={e=>change(e.currentTarget.value)}>
      <option value="postman">Postman collection 2.1.0</option>
      <option value="environment">Postman environment</option>
      <option value="curl">cURL request</option>
      <Show when={direction()==="Import"}><option value="openapi">OpenAPI 3.1 JSON</option></Show>
    </select></label>
    <Show when={direction()==="Import"} fallback={<>
      <p>Export {p.c.id} using {p.env}. Review differences before using a converted request.</p>
      <Show when={format()==="curl"}>
        <label>Request to export<select value={request()} onChange={e=>step(e.currentTarget.value)}><For each={p.c.steps}>{s=><option>{s.id}</option>}</For></select></label>
      </Show>
      <button class="primary" disabled={busy()} onClick={()=>void work(generate)}>Preview export</button>
      <Show when={result()}>{out=><>
        <Fields report={out().report}/>
        <pre aria-label="Export preview">{pretty(out().output)}</pre>
        <button onClick={()=>download(p.c.id+"."+out().format+".json",out().output)}><Icon name="download"/>Save converted JSON</button>
      </>}</Show>
    </>}>
      <Show when={!frozen()}>
        <p>Use synthetic data. Strip credentials and local file paths first. Scripts are preserved only in the original text.</p>
        <div class="svc-fields">
          <label>Import ID<input disabled={format()==="environment"} value={id()} onInput={e=>identify(e.currentTarget.value)}/></label>
          <label>Target service<input disabled={format()==="environment"} value={service()} onInput={e=>choose(e.currentTarget.value)}/></label>
          <label>Environment ID<input value={environment()} onInput={e=>select(e.currentTarget.value)}/></label>
        </div>
        <label>Choose source file<input type="file" onChange={e=>{const f=e.currentTarget.files?.[0];void work(()=>file(f))}}/></label>
        <label>Source text<textarea class="code-input" rows={7} value={text()} spellcheck={false} placeholder={format()==="curl"?"curl '/items/p2?region=north'":"Paste JSON here"} onInput={e=>input(e.currentTarget.value)}/></label>
        <Show when={format()!=="environment"}><label>{format()==="postman"?"Environment JSON":format()==="curl"?"Optional stdin bytes in base64":"Parameter values as JSON"}
          <textarea class="code-input" rows={2} value={extra()} onInput={e=>data(e.currentTarget.value)}/></label></Show>
        <Show when={format()==="postman"}><label>Local auth alias<input placeholder="Optional, e.g. buyer" value={binding()} onInput={e=>alias(e.currentTarget.value)}/></label></Show>
        <button disabled={busy()||p.running||!text()} class="primary" onClick={()=>void work(begin)}>Stage conversion</button>
      </Show>
      <Show when={stage()}>{v=><>
        <div class="pair"><b>{v().converted} of {v().total} converted</b><span class="tag">{label(v().state)}</span></div>
        <div class="cluster">
          <Show when={v().state==="staged"}>
            <button disabled={busy()} onClick={()=>void work(()=>convert(1))}>Convert one</button>
            <button class="primary" disabled={busy()} onClick={()=>void work(()=>convert(16))}>Convert next batch</button>
          </Show>
          <Show when={frozen()}><button disabled={busy()} onClick={()=>void work(async()=>{
            update(await call<Stage>("cancel",{id:v().id}));say("Conversion canceled. No draft changed.")
          })}>Cancel conversion</button></Show>
          <Show when={v().state==="accepted"}><button disabled={busy()||p.running} onClick={()=>void work(undo)}>Restore prior draft</button></Show>
        </div>
        <Fields report={v().report}/>
        <Show when={v().changes.length}><details class="svc-fold"><summary>{v().changes.length} field changes</summary>
          <div class="client-outcomes"><For each={v().changes}>{item=><div class="client-record">
            <code>{item.path}</code><small>{item.op} · {JSON.stringify(item.from)} → {JSON.stringify(item.to)}</small>
          </div>}</For></div>
        </details></Show>
        <div class="cluster">
          <Show when={v().state==="review"}><button class="primary" disabled={busy()||p.running} onClick={()=>void work(adopt)}>Accept as draft</button></Show>
          <Show when={["review","accepted"].includes(v().state)}><button onClick={()=>void work(async()=>{
            const data=await call<{source:Dict}>("source",{id:v().id})
            show(pretty(data.source))
          })}>Inspect original</button></Show>
          <button onClick={()=>download("conversion-report.json",{report:v().report,changes:v().changes})}>Save report</button>
        </div>
        <Show when={original()}><pre aria-label="Original inert source">{original()}</pre></Show>
      </>}</Show>
    </Show>
  </Panel>
}
