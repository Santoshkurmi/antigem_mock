import {For,Show,createMemo,createResource,createSignal,onMount} from "solid-js"
import {Catalog,Failure,Model,Provider,download,errorText,number} from "./api"
import {Panel,Copy,type Context} from "./sections"
import {Icon} from "./icons"
import "./editors.css"

const families:Provider[]=["openai","anthropic","gemini"]
const display:Record<Provider,string>={openai:"OpenAI",anthropic:"Anthropic",gemini:"Gemini"}
const integrations=[
  {name:"Chat Completions",provider:"openai",base:"/openai/v1",path:"/chat/completions",versions:["v1"]},
  {name:"Responses",provider:"openai",base:"/openai/v1",path:"/responses",versions:["v1"]},
  {name:"Open Responses compatible",provider:"openai",base:"/openresponses/v1",path:"/responses",versions:["v1"]},
  {name:"Messages",provider:"anthropic",base:"/anthropic",path:"/v1/messages",versions:["2026-10-21","2023-06-01"]},
  {name:"Messages gateway",provider:"anthropic",base:"/anthropic-gateway",path:"/v1/messages",versions:["2026-10-21","2023-06-01"]},
  {name:"GenerateContent",provider:"gemini",base:"/gemini",path:"/models",versions:["v1beta","v1"]}
] as const

export function Providers(p:Context){
  const [catalog]=createResource(()=>p.api.get("catalog"))
  const [selected,set]=createSignal<number>(0)
  const [version,setVersion]=createSignal<string>("v1")
  const [model,setModel]=createSignal("")
  const [phone,setPhone]=createSignal(false)
  const [address,setAddress]=createSignal("")
  const validAddress=()=>{
    const octets=address().split(".")
    if(octets.length!==4||!octets.every(s=>/^(0|[1-9]\d{0,2})$/.test(s)&&Number(s)<256))return false
    const [a,b=0]=octets.map(Number)
    return a===10||(a===172&&b>=16&&b<=31)||(a===192&&b===168)||(a===169&&b===254)
  }
  const preset=()=>integrations[selected()]!
  const models=()=>catalog()?.catalog.models.filter(m=>m.provider===preset().provider&&m.lifecycle!=="retired")??[]
  const base=()=>phone()
    ?"http://"+(validAddress()?address():"<PC-IP>")+":"+new URL(p.workspace.service).port+preset().base
    :p.workspace.service+preset().base
  const id=()=>model()||models()[0]?.id||"MODEL_ID"
  const path=()=>preset().provider==="gemini"?"/"+version()+"/models/"+id()+":generateContent":preset().path
  const snippet=createMemo(()=>{
    const prefix='api_key="TEST_KEY", base_url="'+base()+'"'
    const msg='[{"role": "user", "content": "Hello"}]'
    if(preset().provider==="openai"){
      const use=preset().path==="/responses"?'responses.create(model="'+id()+'", input="Hello")':'chat.completions.create(model="'+id()+'", messages='+msg+')'
      return "from openai import OpenAI\n\nclient = OpenAI("+prefix+", max_retries=0)\nreply = client."+use+"\nprint(reply)"
    }
    if(preset().provider==="anthropic")return 'from anthropic import Anthropic\n\nclient = Anthropic('+prefix+', max_retries=0)\nreply = client.messages.create(\n    model="'+id()+'", max_tokens=128,\n    messages='+msg+',\n    extra_headers={"anthropic-version": "'+version()+'"}\n)\nprint(reply)'
    return 'from google import genai\n\nclient = genai.Client(api_key="TEST_KEY", http_options={\n    "base_url": "'+base()+'", "api_version": "'+version()+'"\n})\nprint(client.models.generate_content(\n    model="'+id()+'", contents="Hello"\n))'
  })
  return <div class="two profiles">
    <Panel title="Choose a model provider">
      <div class="stack tight"><For each={integrations}>{(item,i)=>
        <button class="choice" aria-pressed={i()===selected()} onClick={()=>{set(i());setVersion(item.versions[0]);setModel("")}}>
          <span class={"mark "+item.provider}>{display[item.provider][0]}</span>
          <span><b>{display[item.provider]}</b><small>{item.name}</small></span>
          <Icon name={selected()===i()?"check":"right"}/>
        </button>
      }</For></div>
    </Panel>
    <Panel title="Connect your chat app">
      <Show when={p.workspace.lan} fallback={<p>Testing from a phone? Start a new session with <code>antigem-mock ui --host 0.0.0.0 --port 8080</code> on trusted Wi-Fi.</p>}>
        <label>App location<select onChange={e=>setPhone(e.currentTarget.value==="phone")}>
          <option value="here">This computer</option><option value="phone">Phone on the same Wi-Fi</option>
        </select></label>
        <Show when={phone()}>
          <label>Computer’s Wi-Fi IPv4 address<input placeholder="192.168.1.20" value={address()} onInput={e=>setAddress(e.currentTarget.value.trim())}/></label>
          <p>Find the private IPv4 address in your computer’s network settings. Use a test key on trusted Wi-Fi. HTTP is unencrypted.</p>
          <Show when={address()&&!validAddress()}><p role="alert">Enter a private IPv4 address without a port.</p></Show>
        </Show>
      </Show>
      <h3>Base URL</h3>
      <div class="pair"><code class="break">{base()}</code><Show when={!phone()||validAddress()}><Copy text={base()}/></Show></div>
      <div class="formgrid">
        <label>API version<select value={version()} onChange={e=>setVersion(e.currentTarget.value)}><For each={preset().versions}>{v=><option value={v}>{v}</option>}</For></select></label>
        <label>Model<select onChange={e=>setModel(e.currentTarget.value)}><For each={models()}>{m=><option>{m.id}</option>}</For></select></label>
      </div>
      <div class="url"><span>POST</span><code>{path()}</code></div>
      <Show when={!phone()} fallback={<p>In your app, choose this provider, paste the base URL and a new test key, then select <b>{id()}</b> and send <b>Hello</b>. Check Requests here for the result.</p>}>
      <div class="pair"><h3>Python SDK</h3><Copy text={snippet()}/></div>
      <pre data-testid="sdk-example">{snippet()}</pre>
      <p>Replace TEST_KEY locally with a synthetic test token. The version selector changes the snippet. Server startup options still govern which versions are enabled.</p>
      </Show>
      <button onClick={()=>p.go("Test keys")}>Manage test keys <Icon name="arrow"/></button>
    </Panel>
  </div>
}

type Diff={from:number;to:number;added:Model[];changed:Model[];removed:Model[]}
type Dry={pinned:boolean;draft:boolean;revision:number;visible:number;models:unknown[];discovery_allowed:boolean;blocked?:string;decision?:{winner?:string;reason?:string};plan?:unknown}
type Saved={source:Catalog;rows:Model[];selected:number}
export const modelID=(m:Pick<Model,"id"|"provider">)=>m.provider+"/"+m.id
const same=(a:unknown,b:unknown)=>JSON.stringify(a)===JSON.stringify(b)
function fresh():Model{return {id:"",provider:"openai",context:8192,output:1024,modalities:["text"],stream:true,tools:false,thinking:false,lifecycle:"active"}}
function compare(old:Model[],next:Model[]){
  const left=new Map(old.map(m=>[modelID(m),m]))
  const right=new Map(next.map(m=>[modelID(m),m]))
  return [...new Set([...left.keys(),...right.keys()])].filter(k=>!same(left.get(k),right.get(k)))
}
function DryRun(p:{context:Context;source:Catalog;draft:Catalog["catalog"];model:Model}){
  const [keys]=createResource(()=>p.context.api.get("keys"))
  const [chosen,setKey]=createSignal(0)
  const [prompt,setText]=createSignal("Hello")
  const [result,setResult]=createSignal<Dry>()
  const [issue,warn]=createSignal("")
  const run=async()=>{
    setResult(undefined)
    warn("")
    try{
      setResult(await p.context.api.post<Dry>("profiles/preview",{key_id:chosen()||keys()?.keys[0]?.id,
        prompt:prompt(),provider:p.model.provider,model:p.model.id,expected:p.source.revision,catalog:p.draft}))
    }catch(e){warn(errorText(e))}
  }
  return <div class="stack tight">
    <p>Check discovery and rule selection without sending traffic or reserving credits.</p>
    <label>View as test key<select value={chosen()} onChange={e=>{setKey(+e.currentTarget.value);setResult(undefined)}}>
      <For each={keys()?.keys}>{k=><option value={k.id}>#{k.id} · {k.label??"Test"} · {k.provider??"All providers"}</option>}</For>
    </select></label>
    <label>Sample message<textarea rows="3" value={prompt()} maxLength={4096} onInput={e=>{setText(e.currentTarget.value);setResult(undefined)}}/></label>
    <button class="primary" disabled={!keys()?.keys.length} onClick={()=>void run()}>Preview as key</button>
    <Show when={issue()}><div role="alert" class="warning">{issue()}</div></Show>
    <Show when={result()}>{r=><div class="stack tight">
      <div class="pair"><strong>{r().visible} visible models</strong><span class="tag">{r().pinned?"Pinned r"+r().revision:"Candidate"}</span></div>
      <Show when={!r().discovery_allowed}><p>Model discovery is outside this key’s scope.</p></Show>
      <details><summary>List response · first 100</summary><pre>{JSON.stringify(r().models,null,2)}</pre></details>
      <Show when={r().blocked||r().decision?.reason} fallback={<div class="winner">Matched {r().decision?.winner}</div>}>
        <div class="warning">{r().blocked??r().decision?.reason}</div>
      </Show>
      <Show when={r().plan}><pre>{JSON.stringify(r().plan,null,2)}</pre></Show>
    </div>}</Show>
  </div>
}
export function Models(p:Context){
  const cached=p.api.drafts.get("catalog") as Saved|undefined
  const [source,setSource]=createSignal<Catalog|undefined>(cached?.source)
  const [rows,setRows]=createSignal<Model[]>(cached?.rows??[])
  const [index,select]=createSignal(cached?.selected??0)
  const [tab,setTab]=createSignal<"fields"|"preview">("fields")
  const [query,setQuery]=createSignal("")
  const [filter,setFilter]=createSignal("all")
  const [amount,setAmount]=createSignal(50)
  const [review,setReview]=createSignal<Diff>()
  let reviewed=""
  const [remote,setRemote]=createSignal<Catalog>()
  const [notice,setNotice]=createSignal("")
  const [error,warn]=createSignal("")
  const [confirm,setConfirm]=createSignal("")
  const [busy,setBusy]=createSignal(false)
  let file!:HTMLInputElement
  let editor!:HTMLDivElement
  const model=()=>rows()[index()]
  const draft=():Catalog["catalog"]=>({schema:"antigem.catalog/v1",models:rows()})
  const changed=createMemo(()=>compare(source()?.catalog.models??[],rows()))
  const filtered=createMemo(()=>rows().map((m,i)=>({m,i})).filter(({m})=>(filter()==="all"||filter()===m.provider||filter()===m.lifecycle)&&
    (modelID(m)+" "+(m.aliases??[]).join(" ")).toLowerCase().includes(query().trim().toLowerCase())))
  function remember(){
    if(changed().length)p.api.drafts.set("catalog",{source:source(),rows:rows(),selected:index()})
    else p.api.drafts.delete("catalog")
  }
  function reset(active:Catalog){
    setSource(active);setRows(active.catalog.models);select(0);setReview(undefined);setRemote(undefined)
    setTab("fields");warn("");setConfirm("");p.api.drafts.delete("catalog")
  }
  const load=async()=>{
    try{reset(await p.api.get("catalog"))}catch(e){warn(errorText(e))}
  }
  onMount(()=>{if(!cached)void load()})
  function change(list:Model[],i=index()){
    setRows(list);select(i);setReview(undefined);setNotice("");setConfirm("");warn("");remember()
  }
  function update(patch:Partial<Model>){
    change(rows().map((m,i)=>i===index()?{...m,...patch}:m))
  }
  function pick(i:number){
    select(i);setTab("fields");setReview(undefined);setConfirm("");warn("")
    if(matchMedia("(max-width:770px)").matches)editor?.scrollIntoView({block:"start"})
  }
  function add(copy?:Model){
    if(rows().length>=2048){warn("The catalog is full.");return}
    const next=copy?{...copy,id:copy.id+"-copy",aliases:[]}:fresh()
    setQuery("");setFilter("all");setTab("fields")
    change([...rows(),next],rows().length)
    const origin=document.activeElement
    requestAnimationFrame(()=>{
      if(editor?.isConnected&&document.activeElement===origin&&model()===next){
        editor.querySelector("input")?.focus()
      }
    })
  }
  function rebase(){
    const newest=remote()!
    const local=changed()
    const list=newest.catalog.models.filter(m=>!local.includes(modelID(m)))
    list.push(...rows().filter(m=>local.includes(modelID(m))))
    reset(newest)
    change(list,Math.max(0,list.findIndex(m=>local.includes(modelID(m)))))
    setNotice("Draft rebased. Review again before activation.")
  }
  const action=async(mode:"preview"|"activate"|"rollback",raw?:string)=>{
    const base=source()
    if(!base||busy())return
    const frozen=JSON.stringify(draft())
    if(mode==="activate"&&(!review()||reviewed!==frozen)){warn("Review the current draft first.");return}
    if(mode!=="rollback"&&rows().some(m=>[m.input_micros_per_million,m.output_micros_per_million].some(n=>n!=null&&!Number.isSafeInteger(n)))){
      warn("Use integer prices within the browser’s safe range.");return
    }
    setBusy(true);warn("");setNotice("")
    try{
      const params=mode==="rollback"?{expected:base.revision}:raw?'{"expected":'+base.revision+',"catalog":'+raw+'}':{expected:base.revision,catalog:draft()}
      const diff=await p.api.post<Diff>("catalog/"+mode,params)
      if(mode==="preview"){
        if(JSON.stringify(draft())!==frozen){warn("The draft changed during review. Review again.");return}
        if(raw){change((JSON.parse(raw) as Catalog["catalog"]).models,0);setTab("fields")}
        reviewed=JSON.stringify(draft())
        setReview(diff)
      }else{
        await load()
        setNotice((mode==="activate"?"Catalog activated":"Prior catalog restored")+" · r"+diff.to)
        p.refresh()
      }
    }catch(e){
      if(e instanceof Failure&&e.status===409&&e.message==="stale_revision"){
        setRemote(await p.api.get("catalog"));setReview(undefined)
      }else warn(errorText(e))
    }finally{setBusy(false);setConfirm("")}
  }
  async function upload(){
    const item=file.files?.[0]
    file.value=""
    if(!item)return
    try{
      if(item.size>1024*1024)throw new Error()
      const text=await item.text()
      const parsed=JSON.parse(text) as Catalog["catalog"]
      if(parsed.schema!=="antigem.catalog/v1"||!Array.isArray(parsed.models))throw new Error()
      if(parsed.models.some(m=>[m.input_micros_per_million,m.output_micros_per_million].some(n=>n!=null&&!Number.isSafeInteger(n)))){
        warn("Use safe whole numbers for catalog prices.");return
      }
      await action("preview",text)
    }catch{warn("Choose a catalog JSON file up to 1 MiB.")}
  }
  function numeric(field:"output"|"context"|"temperature_milli"|"input_micros_per_million"|"output_micros_per_million",title:string,optional=false){
    return <label>{title}<input type="number" min={optional?0:1} step="1" value={model()?.[field]??""}
      onInput={e=>update({[field]:e.currentTarget.value===""&&optional?undefined:e.currentTarget.valueAsNumber})}/></label>
  }
  return <div class="stack">
    <div class="pair rail">
      <div class="cluster"><span class="tag">Live r{source()?.revision??"…"}</span>
      <b>{changed().length?changed().length+" draft change"+(changed().length===1?"":"s"):"Up to date"}</b></div>
      <div class="cluster"><input ref={file} hidden type="file" accept=".json" aria-label="Catalog file" onChange={()=>void upload()}/>
        <button onClick={()=>file.click()}><Icon name="upload"/>Import JSON</button>
        <button onClick={()=>download("catalog.json",draft())}>Export draft</button>
        <button onClick={()=>setConfirm("rollback")}>Rollback</button>
        <button onClick={()=>void action("preview")} class="primary" disabled={!changed().length||busy()}>Review changes</button>
      </div>
    </div>
    <Show when={error()}><div class="warning" role="alert">{error()}</div></Show>
    <Show when={notice()}><div role="status" class="banner">{notice()}</div></Show>
    <Show when={confirm()}><div class="banner stack tight"><b>{confirm()==="rollback"?"Restore the previous catalog as a new revision?":"Discard the local draft?"}</b>
      <p>Any unsaved model edits will be discarded. Existing pinned requests keep their revision.</p>
      <div class="cluster"><button onClick={()=>setConfirm("")}>Cancel</button>
        <button onClick={()=>confirm()==="rollback"?void action("rollback"):reset(source()!)}>Confirm {confirm()}</button></div></div></Show>
    <Show when={remote()}>{d=><Panel title="Catalog changed on the server">
      <p>Your base is r{source()?.revision}. The server is at r{d().revision}. Compare both sets before continuing.</p>
      <div class="formgrid"><div><b>Your changes</b><pre>{changed().join("\n")}</pre></div>
        <div><b>Server changes</b><pre>{compare(source()!.catalog.models,d().catalog.models).join("\n")}</pre></div></div>
      <div class="cluster"><button onClick={()=>reset(d())}>Use server copy</button><button class="primary" onClick={rebase}>Keep my changed models</button></div>
      <small>This preserves unrelated server changes. Your version wins on matching model IDs, including deletions.</small>
    </Panel>}</Show>
    <Show when={review()}>{d=><Panel title={`Review r${d().from} → r${d().to}`}>
      <div class="diff"><For each={["added","changed","removed"] as const}>{k=><div>
        <strong>{d()[k].length} {k}</strong><For each={d()[k]}>{v=><code>{modelID(v)}</code>}</For>
      </div>}</For></div>
      <div class="cluster"><button onClick={()=>setReview(undefined)}>Continue editing</button>
        <button class="primary" disabled={busy()||!changed().length} onClick={()=>void action("activate")}>Activate catalog</button></div>
    </Panel>}</Show>
    <div class="split">
      <Panel title={number(rows().length)+" models"} tools={<button class="primary" onClick={()=>add()} disabled={!source()}><Icon name="plus"/>Add model</button>}>
        <div class="formgrid"><input type="search" aria-label="Search models" value={query()} onInput={e=>setQuery(e.currentTarget.value)} placeholder="Search models"/>
        <select aria-label="Filter models" onChange={e=>setFilter(e.currentTarget.value)} value={filter()}><option value="all">All providers</option>
          <For each={[...families,"retired"]}>{v=><option>{v}</option>}</For>
        </select></div>
        <div class="choices"><For each={filtered().slice(0,amount())} fallback={<p>No models found.</p>}>{({m,i})=>
          <button class="choice" aria-pressed={index()===i} onClick={()=>pick(i)}><span class={"mark "+m.provider}>{display[m.provider][0]}</span>
            <span><b>{m.id||"New model"}</b><small>{display[m.provider]} · {number(m.context)} · {m.lifecycle??"active"}</small></span><Icon name="right"/></button>
        }</For></div>
        <Show when={filtered().length>amount()}><button onClick={()=>setAmount(amount()+50)}>Show more</button></Show>
      </Panel>
      <div ref={editor} class="editor">
        <Show when={model()} fallback={<Panel title="Create a model"><p>Start with a new model or import a catalog.</p></Panel>}>{m=>
          <Panel title={m().id||"New model"} tools={<button onClick={()=>add(m())}><Icon name="copy"/>Duplicate</button>}>
            <div class="tabs"><button aria-pressed={tab()==="fields"} onClick={()=>setTab("fields")}>Configuration</button>
              <button aria-pressed={tab()==="preview"} onClick={()=>setTab("preview")}>Identity preview</button></div>
            <Show when={tab()==="fields"} fallback={<DryRun context={p} model={m()} source={source()!} draft={draft()}/>}>
              <div class="formgrid">
                <label>Model ID<input placeholder="my-model" maxLength={128} value={m().id} onInput={e=>update({id:e.currentTarget.value})}/></label>
                <label>Provider<select value={m().provider} onChange={e=>update({provider:e.currentTarget.value as Provider})}>
                  <For each={families}>{v=><option value={v}>{display[v]}</option>}</For>
                </select></label>
                {numeric("context","Context window")}{numeric("output","Output limit")}
                {numeric("temperature_milli","Temperature × 1,000",true)}
                <label>Availability<select value={m().lifecycle??"active"} onChange={e=>update({lifecycle:e.currentTarget.value})}>
                  <option value="active">Active</option><option value="deprecated">Deprecated</option><option value="retired">Disabled</option>
                </select></label>
              </div>
              <label>Aliases, separated by commas<input value={m().aliases?.join(",")??""} onChange={e=>update({aliases:e.currentTarget.value.split(",").map(t=>t.trim()).filter(Boolean)})}/></label>
              <div class="cluster toggles">
                <For each={["stream","tools","thinking"] as const}>{v=><label><input type="checkbox" checked={m()[v]} onChange={e=>update({[v]:e.currentTarget.checked})}/>{v}</label>}</For>
                <For each={["image","audio","video"]}>{v=><label><input type="checkbox" checked={m().modalities?.includes(v)??false} onChange={e=>{
                  const values=m().modalities??["text"]
                  update({modalities:e.currentTarget.checked?[...values,v]:values.filter(x=>x!==v)})
                }}/>{v}</label>}</For>
              </div>
              <div><h3>Catalog price metadata</h3><small>Micro-units per million tokens. Virtual accounts use their own explicit rate table.</small></div>
              <div class="formgrid">{numeric("input_micros_per_million","Input price",true)}{numeric("output_micros_per_million","Output price",true)}</div>
              <div class="cluster"><button onClick={()=>update({lifecycle:m().lifecycle==="retired"?"active":"retired"})}>{m().lifecycle==="retired"?"Enable model":"Disable model"}</button>
                <button class="destructive" onClick={()=>{const next=rows().filter((_,i)=>i!==index());change(next,0)}}>Remove from draft</button>
                <Show when={changed().length}><button onClick={()=>setConfirm("discard")}>Discard draft</button></Show>
              </div>
            </Show>
          </Panel>
        }</Show>
      </div>
    </div>
  </div>
}
