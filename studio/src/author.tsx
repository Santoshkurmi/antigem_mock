import {For,Show,createMemo,createSignal,onCleanup,onMount} from "solid-js"
import {Failure,errorText,label} from "./api"
import {Context,Panel} from "./sections"
import {AuthorContext,Doc,Source,Inspection,Evaluation,Tab,obj,list,word,num,fixture,pretty,differences,chunks} from "./doc"
import Rules from "./rules"
import Loops from "./loops"
import {Icon} from "./icons"
import "./author.css"

type Saved={base:Source;doc:Doc;sample:string;index:number;raw?:{text:string;format:"JSON"|"YAML"}}
const examples=[["hello","Hello"],["lost-confirmation","Lost confirmation"],["one-gib","1 GiB ledger"],["long-run","10,000 turns"],["probability","Weighted replies"],["templates","Reusable templates"]] as const
const tabs:Tab[]=["Rules","Loops","Test input","JSON","YAML"]
function fileSave(text:string,ext:string){
  const url=URL.createObjectURL(new Blob([text],{type:"text/plain"}))
  const link=document.createElement("a")
  link.download="scenario."+ext
  link.href=url
  link.click()
  setTimeout(()=>URL.revokeObjectURL(url),1000)
}
export default function Author(p:Context){
  const stored=p.api.drafts.get("scenario") as Saved|undefined
  const [base,setBase]=createSignal<Source>(stored?.base??{revision:0})
  const [doc,setDoc]=createSignal<Doc>(stored?.doc??{})
  const [check,checked]=createSignal<Inspection>()
  const [tab,open]=createSignal<Tab>(stored?.raw?.format??"Rules")
  const [selected,select]=createSignal(stored?.index??0)
  const [error,warn]=createSignal("")
  const [notice,tell]=createSignal("")
  const [sample,setRequest]=createSignal(stored?.sample??fixture("hello"))
  const [currentExample,preset]=createSignal("hello")
  const [state,setState]=createSignal("")
  const [provider,setProvider]=createSignal("openai")
  const [seed,setSeed]=createSignal("")
  const [path,setPath]=createSignal("last_user.text")
  const [probe,result]=createSignal<Evaluation>()
  const [raw,write]=createSignal(stored?.raw?.text??"")
  const [modified,dirty]=createSignal(!!stored?.raw)
  const [review,publish]=createSignal(false)
  const [busy,wait]=createSignal(false)
  const [remote,conflict]=createSignal<Source>()
  const [undo,back]=createSignal<Doc[]>([])
  const [redo,forward]=createSignal<Doc[]>([])
  const [loaded,ready]=createSignal(false)
  const changed=createMemo(()=>differences(base().document??{},doc()))
  const sourceView=()=>tab()==="JSON"||tab()==="YAML"
  const next=()=>Math.max(num(doc().revision),base().revision+1)
  let serial=0
  let timer=0
  let picker!:HTMLInputElement
  function retain(){
    if(modified()||changed().length){
      p.api.drafts.set("scenario",{base:base(),doc:doc(),sample:sample(),index:selected(),raw:modified()?{text:raw(),format:tab()}:undefined})
    }else p.api.drafts.delete("scenario")
  }
  const contact=(payload:object)=>p.api.post<Inspection>("editor",payload)
  async function validate(candidate:Doc){
    const stamp=++serial
    try{
      const output=await contact({action:"check",document:candidate})
      if(stamp===serial)checked(output)
      return output
    }catch(e){if(stamp===serial)warn(errorText(e))}
  }
  const memory=(items:Doc[],d:Doc)=>{
    const count=Math.max(1,Math.min(40,Math.floor(2_000_000/Math.max(1,JSON.stringify(d).length))))
    return [...items,d].slice(-count)
  }
  function replace(d:Doc){
    serial++;clearTimeout(timer)
    setDoc(d);checked(undefined);result(undefined);warn("");tell("");publish(false);dirty(false)
    if(selected()>=list(d.rules).length)select(0)
    timer=window.setTimeout(()=>void validate(d),250)
    retain()
  }
  function edit(next:Doc){
    if(check()?.read_only)return
    back(a=>memory(a,doc()));forward([])
    replace(next)
  }
  function travel(reverse:boolean){
    const history=reverse?undo():redo()
    const last=history.at(-1)
    if(!last||modified())return
    if(reverse){forward(a=>memory(a,doc()));back(history.slice(0,-1))}
    else{back(a=>memory(a,doc()));forward(history.slice(0,-1))}
    replace(last);open("Rules")
  }
  function install(output:Inspection){
    if(!output.document||output.read_only){
      write(output.json);open("JSON");dirty(false)
      warn("This file needs exact integers. Its source is shown read-only. The previous draft stays intact.")
      checked(output)
      return
    }
    edit(output.document)
    checked(output)
    select(0)
  }
  const example=async()=>{
    wait(true)
    try{
      const data=await contact({action:"example",name:currentExample()})
      install(data);setRequest(fixture(currentExample()));setState("");setSeed("");open("Rules");retain()
    }catch(e){warn(errorText(e))}
    finally{wait(false)}
  }
  async function start(){
    try{
      const server=await p.api.read<Source>("scenario/source")
      if(stored){
        if(server.revision!==stored.base.revision)conflict(server)
        await validate(doc())
      }else{
        setBase(server)
        if(server.read_only){warn("This saved revision includes values outside the browser’s exact integer range. Use the CLI.");return}
        if(server.document){
          setDoc(server.document)
          await validate(doc())
        }else await example()
      }
      ready(true)
    }catch(e){warn(errorText(e))}
  }
  onMount(()=>void start())
  onCleanup(()=>{clearTimeout(timer);serial++;if(loaded())retain()})
  async function parse(text:string,format:"JSON"|"YAML"){
    wait(true);warn("")
    try{
      const parsed=await contact({action:"parse",format:format.toLowerCase(),source:chunks(text)})
      if(parsed.read_only){install(parsed);return}
      if(!parsed.valid){
        warn((parsed.issues??[]).map(e=>e.path+" · "+label(e.code)).join(" / "))
        open(format);write(text);dirty(true)
        return
      }
      install(parsed)
      open("Rules")
      tell("Source loaded into the draft.")
    }catch(e){warn(errorText(e))}
    finally{wait(false);retain()}
  }
  async function source(to:Tab){
    if(modified()){warn("Apply or discard source edits before switching views.");return}
    if(to==="JSON"||to==="YAML"){
      wait(true)
      const details=await validate(doc())
      wait(false)
      if(!details)return
      const text=to==="JSON"?details.json:details.yaml
      if(!text){warn("This document cannot be represented in the safe YAML subset. Use JSON.");return}
      write(text)
    }
    open(to);warn("")
  }
  async function importFile(){
    const file=picker.files?.[0]
    picker.value=""
    if(!file)return
    if(file.size>900000){warn("Choose a smaller scenario for the control envelope.");return}
    const text=await file.text()
    await parse(text,/\.ya?ml$/i.test(file.name)?"YAML":"JSON")
  }
  async function evaluate(selector?:string){
    wait(true);warn("");result(undefined)
    try{
      const request=JSON.parse(sample())
      if(selector)setPath(selector)
      const output=await p.api.post<Evaluation>("editor",{action:"evaluate",document:doc(),request,
        state:state()||undefined,provider:provider(),path:selector||path()||undefined,seed:seed()===""?undefined:Number(seed())})
      result(output)
    }catch(e){warn(e instanceof SyntaxError?"Invalid request JSON.":errorText(e))}
    finally{wait(false)}
  }
  async function inspect(){
    wait(true)
    const v=await validate(doc())
    wait(false)
    if(v?.valid&&!v.read_only)publish(true)
  }
  async function apply(){
    const updated={...doc(),revision:next()}
    wait(true)
    try{
      await p.api.post("scenario",{expected:base().revision,scenario:updated})
      setBase({document:updated,revision:updated.revision})
      replace(updated);back([]);forward([]);conflict(undefined)
      tell("Scenario activated · r"+updated.revision);p.refresh()
    }catch(e){
      if(e instanceof Failure&&e.status===409){conflict(await p.api.read<Source>("scenario/source"));publish(false)}
      else warn(errorText(e))
    }finally{wait(false)}
  }
  function loadRemote(keep:boolean){
    const live=remote()
    if(!live||live.read_only)return
    setBase(live);conflict(undefined);publish(false)
    if(!keep&&live.document){replace(live.document);back([]);forward([]);open("Rules")}
    else retain()
  }
  const parsed=createMemo(()=>{try{return obj(JSON.parse(sample()))}catch{return {}}})
  const context:AuthorContext={
    api:p.api,get document(){return doc()},edit,get index(){return selected()},select,go:v=>void source(v),
    evaluate,get evaluation(){return probe()},error:warn
  }
  return <div class="stack author">
    <Show when={error()}><div role="alert" class="warning">{error()}</div></Show>
    <Show when={notice()}><div role="status" class="banner">{notice()}</div></Show>
    <Show when={loaded()} fallback={<p>Reading the active document…</p>}>
      <fieldset disabled={busy()} class="stack formbody">
        <div class="box inset stack tight">
          <div class="pair rail">
            <div class="cluster"><span class="tag">Live r{base().revision}</span>
              <b>{word(doc().id,"Draft")}</b><small>{changed().length||modified()?"Unsaved draft":"Up to date"}</small>
            </div>
            <div class="cluster">
              <button disabled={!undo().length||modified()} onClick={()=>travel(true)}>Undo</button>
              <button disabled={!redo().length||modified()} onClick={()=>travel(false)}>Redo</button>
              <button disabled={modified()} onClick={()=>picker.click()}>Import</button>
              <input aria-label="Scenario file" ref={picker} hidden type="file" accept=".yaml,.yml,.json" onChange={()=>void importFile()}/>
              <button class="primary" disabled={!changed().length||modified()||!check()?.valid||!!remote()||check()?.read_only} onClick={()=>void inspect()}>Review draft</button>
            </div>
          </div>
          <div class="pair rail">
            <div class="tabs"><For each={tabs}>{t=><button aria-pressed={tab()===t} onClick={()=>void source(t)}>{t}</button>}</For></div>
            <div class="entry"><select aria-label="Example scenario" value={currentExample()} onChange={e=>preset(e.currentTarget.value)}>
              <For each={examples}>{([key,title])=><option value={key}>{title}</option>}</For>
            </select><button disabled={modified()} onClick={()=>void example()}>Load example</button></div>
          </div>
        </div>
        <For each={check()?.issues}>{e=><div class="warning" role="alert"><code>{e.path}</code> · {label(e.code)}</div>}</For>
        <For each={check()?.warnings}>{note=><div class="banner">Priority warning · {note}</div>}</For>
        <Show when={remote()}>{v=><Panel title="Scenario changed on the server">
          <p>The active scenario is now r{v().revision}. The saved and draft documents differ at these paths.</p>
          <pre>{differences(v().document??{},doc()).join("\n")}</pre>
          <div class="cluster"><button onClick={()=>loadRemote(false)}>Load active revision</button>
          <button onClick={()=>loadRemote(true)}>Keep entire local draft</button></div>
        </Panel>}</Show>
        <Show when={review()}><Panel title={"Review candidate r"+next()}>
          <p>The following paths differ from the active scenario. Activation replaces the full document.</p>
          <pre>{changed().join("\n")}</pre>
          <div class="cluster"><button class="primary" onClick={()=>void apply()}>Activate scenario</button><button onClick={()=>publish(false)}>Cancel</button></div>
        </Panel></Show>
        <Show when={probe()}>{e=><div class="banner pair rail"><b>{e().decision.winner?"Matched "+e().decision.winner:"No match · "+label(e().decision.reason??"missing")}</b>
          <Show when={e().sample}><code>{pretty(e().sample?.values)}</code></Show>
          <button class="bare" onClick={()=>void source("Test input")}>Show explanation <Icon name="arrow"/></button>
        </div>}</Show>
        <Show when={tab()==="Rules"}><Rules {...context}/></Show>
        <Show when={tab()==="Loops"}><Loops {...context}/></Show>
        <Show when={tab()==="Test input"}>
          <div class="two">
            <Panel title="Synthetic request" tools={<button class="primary" onClick={()=>void evaluate()}>Run dry test</button>}>
              <div class="formgrid">
                <label>Provider<select value={provider()} onChange={e=>{setProvider(e.currentTarget.value);result(undefined)}}><option>openai</option><option>anthropic</option><option>gemini</option></select></label>
                <label>State override<input value={state()} onInput={e=>{setState(e.currentTarget.value);result(undefined)}} placeholder="Initial state"/></label>
                <label>Seed override<input type="number" value={seed()} onInput={e=>{setSeed(e.currentTarget.value);result(undefined)}} placeholder="Scenario seed"/></label>
                <label>Field probe<input value={path()} onInput={e=>{setPath(e.currentTarget.value);result(undefined)}}/></label>
              </div>
              <textarea class="code-input" rows="12" aria-label="Sample JSON" value={sample()} onInput={e=>{setRequest(e.currentTarget.value);result(undefined)}}/>
              <small>Portable request projection. No client tools, ledger or live cursors are consumed.</small>
            </Panel>
            <div class="stack">
              <Panel title="Message history">
                <IndexList items={list(parsed().messages)} pick={i=>{const field="messages["+i+"].text";setPath(field);void evaluate(field)}}/>
              </Panel>
              <Panel title="Explanation">
                <Show when={probe()} fallback={<p>Run the dry test to see candidate decisions.</p>}>{e=><>
                  <For each={e().decision.candidates}>{r=><details class="line">
                    <summary>{r.id} · {label(r.result)} {r.failed_field}</summary><pre>{pretty(r.checks)}</pre></details>}</For>
                  <pre>{pretty(e().plan??e().decision.expansion??{})}</pre>
                </>}</Show>
              </Panel>
            </div>
          </div>
        </Show>
        <Show when={sourceView()}>
          <Panel title={tab()+" source"} tools={<button onClick={()=>fileSave(raw(),tab().toLowerCase())}>Export source</button>}>
            <textarea class="code-input" aria-label="Scenario source" rows="25" spellcheck={false} readOnly={check()?.read_only}
              value={raw()} onInput={e=>{write(e.currentTarget.value);dirty(true);publish(false)}}/>
            <div class="cluster"><button class="primary" disabled={!modified()} onClick={()=>void parse(raw(),tab() as "JSON"|"YAML")}>Apply source</button>
              <button onClick={()=>{dirty(false);open("Rules");warn("");void validate(doc())}}>Discard source edits</button>
            </div>
          </Panel>
        </Show>
      </fieldset>
    </Show>
  </div>
}
function IndexList(p:{items:unknown[];pick:(i:number)=>void}){
  return <For each={p.items.slice(0,64)} fallback={<p>No messages in the current sample.</p>}>{(item,i)=>{
    const v=item as {role?:string;content?:string}
    return <button class="choice" onClick={()=>p.pick(i())}><span class="mark">{i()+1}</span><span><b>{v?.role}</b>
      <small>{typeof v?.content==="string"?v.content.slice(0,130):"Structured content"}</small></span><Icon name="search"/></button>
  }}</For>
}
