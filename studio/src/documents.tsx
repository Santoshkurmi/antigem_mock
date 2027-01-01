import {createSignal,For,onMount,Show} from "solid-js"
import {errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {ClientProps,EditorProps} from "./protocols"
import type {Dict} from "./service-types"

type Config={templates:Record<string,string>;custom_mime:string;mirror:Dict;binary_refs:string[];wsdl?:number[]}
type Profile={service:string;media:Record<string,string>;examples:Record<string,string>;refs:string[]}
type Catalog={profiles:Profile[];wsdl:string;wsdl_sha256:string;action_name:string}
type Report={fields:Dict;passed:boolean;failed:string[];response:string;status:number}
const kinds:Record<string,string>={text:"Plain text",custom:"Custom media",html:"HTML",csv:"CSV",xml:"XML",soap11:"SOAP 1.1",soap12:"SOAP 1.2"}

export function Editor(p:EditorProps){
  const cfg=()=>p.service.config as Config
  const [type,select]=createSignal("csv")
  function update(value:string){
    try{
      if(type()==="mirror")p.change({...cfg(),mirror:JSON.parse(value)})
      else p.change({...cfg(),templates:{...cfg().templates,[type()]:value}})
      p.issue("")
    }catch{p.issue("Use JSON with trace, lines and an optional reference.")}
  }
  async function read(file?:File){
    if(!file)return
    if(file.size>4096||!file.size){p.issue("Choose a local WSDL of 1 to 4096 bytes.");return}
    try{
      p.change({...cfg(),wsdl:Array.from(new Uint8Array(await file.arrayBuffer()))})
      p.issue("")
    }catch{p.issue("Could not read the selected file.")}
  }
  return <Panel title="Document templates">
    <p>Choose a template to edit. The Mirror fields generate XML and both SOAP examples. The review checks the local WSDL against the built-in contract. Remote imports and attachments are unavailable.</p>
    <label>Local WSDL<input type="file" accept=".wsdl,.xml" onChange={e=>void read(e.currentTarget.files?.[0])}/></label>
    <small>{cfg().wsdl?cfg().wsdl?.length+" bytes loaded":"Built-in Mirror contract"}</small>
    <label>Custom media type<input value={cfg().custom_mime} onChange={e=>p.change({...cfg(),custom_mime:e.currentTarget.value})}/></label>
    <label>Template format<select value={type()} onChange={e=>select(e.currentTarget.value)}>
      <For each={["csv","text","html","custom","mirror"]}>{k=><option value={k}>{kinds[k]??"Mirror fields"}</option>}</For>
    </select></label>
    <label>Template body<textarea rows="8" value={type()==="mirror"?pretty(cfg().mirror):cfg().templates[type()]} onChange={e=>update(e.currentTarget.value)}/></label>
    <p>Review and activate changes before using the document client. HTML stays as source text.</p>
    <button onClick={p.open}>Open document client</button>
  </Panel>
}

export default function DocumentClient(p:ClientProps){
  const [catalog,setCatalog]=createSignal<Catalog>()
  const [service,choose]=createSignal(p.project.active?.services.find(v=>v.kind==="documents")?.id??"")
  const selected=()=>catalog()?.profiles.find(v=>v.service===service())
  const [kind,select]=createSignal("csv"),[key,setKey]=createSignal(1)
  const [body,write]=createSignal(""),[assertions,check]=createSignal("{}")
  const [result,show]=createSignal<Report>(),[busy,lock]=createSignal(false),[issue,warn]=createSignal("")
  const [action,name]=createSignal("")
  function reset(){show();warn("")}
  function sample(k:string){
    reset();select(k);name(catalog()?.action_name??"")
    const text=selected()?.examples[k]??""
    write(text)
    check(pretty(["text","html","custom"].includes(k)?{"/text":text}:{}))
  }
  onMount(async()=>{
    try{
      setCatalog(await p.api.post<Catalog>("service-documents",{action:"documents_status"}))
      sample("csv")
    }catch(e){warn(errorText(e))}
  })
  async function run(){
    lock(true);reset()
    try{
      const data=await p.api.post<Report>("service-documents",{action:"documents_check",expected:p.project.revision,
        key_id:key(),service:service(),kind:kind(),body:body(),assertions:JSON.parse(assertions()),
        action_name:kind().startsWith("soap")?action():undefined})
      show(data)
    }catch(e){warn(e instanceof SyntaxError?"Use a JSON object of paths and expected strings.":errorText(e))}
    finally{lock(false)}
  }
  function capture(fields:Dict){
    const values:Record<string,string>={}
    function visit(v:unknown,path:string){
      if(Object.keys(values).length===16)return
      if(typeof v==="string")values[path]=v
      else if(v&&typeof v==="object")for(const [k,child] of Object.entries(v))visit(child,path+"/"+k)
    }
    visit(fields,"")
    check(pretty(values));reset()
  }
  return <div class="two">
    <div class="stack">
      <Panel title="Document client">
        <fieldset class="svc-unset" disabled={busy()}>
          <div class="two">
            <label>Document service<select onChange={e=>{choose(e.currentTarget.value);sample(kind())}}>
              <For each={catalog()?.profiles}>{v=><option>{v.service}</option>}</For>
            </select></label>
            <label>Service key ID<input type="number" min="1" value={key()} onInput={e=>{setKey(e.currentTarget.valueAsNumber);reset()}}/></label>
          </div>
          <label>Document format<select value={kind()} onChange={e=>sample(e.currentTarget.value)}>
            <For each={Object.entries(kinds)}>{([k,title])=><option value={k} selected={kind()===k}>{title}</option>}</For>
          </select></label>
          <code class="svc-command">POST /services/v1/{service()}/{kind()} · {selected()?.media[kind()]}</code>
          <Show when={kind().startsWith("soap")}>
            <label>SOAP action<input value={action()} onInput={e=>{name(e.currentTarget.value);reset()}}/></label>
          </Show>
          <label>Document source<textarea rows="10" value={body()} onInput={e=>{write(e.currentTarget.value);reset()}}/></label>
          <label>Field assertions<textarea rows="6" value={assertions()} onInput={e=>{check(e.currentTarget.value);reset()}}/></label>
          <small>Use up to 16 paths such as /rows/0/1, /lines/0 or /fault. Array positions start at zero.</small>
          <div class="cluster">
            <button class="primary" disabled={!selected()} onClick={()=>void run()}>Check document</button>
            <button onClick={()=>sample(kind())}>Load example</button>
          </div>
        </fieldset>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="Structural comparison">
        <Show when={result()} fallback={<p>Check a document to inspect parsed fields and the response source.</p>}>{v=><>
          <strong role="status">{v().passed?"Document matched":"Document check failed"} · HTTP {v().status}</strong>
          <For each={v().failed}>{s=><code class="svc-command">Mismatch at {s}</code>}</For>
          <pre>{pretty(v().fields)}</pre>
          <button onClick={()=>capture(v().fields)}>Use fields as assertions</button>
          <h3>Response source</h3>
          <pre>{v().response}</pre>
        </>}</Show>
      </Panel>
      <Panel title="Mirror contract">
        <p>Declared binary references</p>
        <For each={selected()?.refs}>{ref=><code class="svc-command">{ref}</code>}</For>
        <details><summary>Review WSDL and digest</summary><pre>{catalog()?.wsdl}</pre><code class="svc-command">{catalog()?.wsdl_sha256}</code></details>
      </Panel>
    </div>
  </div>
}
