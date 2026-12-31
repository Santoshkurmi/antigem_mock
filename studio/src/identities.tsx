import {For,Show,createSignal,createResource,createMemo,Switch,Match} from "solid-js"
import {Api,Failure,Ledger,Model,Rate,RulePrice,TestKey,errorText,number} from "./api"
import {Panel,Secret,type Context} from "./sections"
import {Icon} from "./icons"
import {modelID} from "./profiles"

type Rates={api:Api;selected:TestKey;ledger:Ledger;models:Model[];refresh:()=>Promise<unknown>}
function Pricing(p:Rates){
  const current=p.ledger.bindings[p.selected.id]
  const initial=p.ledger.ledger.policies[current??""]
  const [name,setName]=createSignal(current??p.selected.label??"account"+p.selected.id)
  const [policy,set]=createSignal<RulePrice>(initial??{limits:{window_ms:60_000,requests:100,streams:2},prices:{},
    usage:{kind:"fixed",input:12,output:4,reserve_output:4},on_failure:"none",on_cancel:"none"})
  const [target,select]=createSignal(modelID(p.models.find(m=>!p.selected.provider||p.selected.provider===m.provider)??{provider:"openai",id:"demo-a"}))
  const [conflict,showConflict]=createSignal<Ledger>()
  const [version,useVersion]=createSignal(p.ledger.ledger.revision)
  const [notice,tell]=createSignal("")
  const [review,check]=createSignal(false)
  const [busy,working]=createSignal(false)
  const [confirm,setConfirm]=createSignal("")
  const patch=(change:Partial<RulePrice>)=>{set(v=>({...v,...change}));check(false)}
  const update=async (action:string)=>{
    working(true)
    try{
      const cmd:Record<string,unknown>={action,expected:version()}
      if(action==="account"||action==="update"){
        const entries=Object.values(policy().prices)
        if(entries.some(r=>![r.input,r.output,r.cache_read??0,r.cache_write??0].every(n=>Number.isSafeInteger(n)&&n>=0))){
          tell("Use nonnegative whole numbers for every rate.");return
        }
      }
      if(action==="account"){cmd.name=name();cmd.key_id=p.selected.id}
      else cmd.account=name()
      if(action==="account"||action==="update")cmd.policy=policy()
      await p.api.post("ledger",cmd)
      tell("Wallet updated.")
      await p.refresh()
    }catch(e){
      if(e instanceof Failure&&e.message==="stale_revision"){showConflict(await p.api.get("ledger"));check(false)}
      else tell(errorText(e)+" · Check the active ledger before saving again.")
    }
    finally{working(false);setConfirm("")}
  }
  function limit(field:"window_ms"|"requests"|"tokens"|"budget"|"streams",title:string){
    return <label>{title}<input type="number" min={field==="window_ms"?1:0} step="1" placeholder="Unlimited"
      value={policy().limits[field]??""} onInput={e=>patch({limits:{...policy().limits,[field]:e.currentTarget.value===""?null:e.currentTarget.valueAsNumber}})}/></label>
  }
  function usage(field:"input"|"output"|"reserve_output",title:string){
    return <label>{title}<input type="number" min={0} step="1" value={policy().usage[field]??""}
      onInput={e=>patch({usage:{...policy().usage,[field]:e.currentTarget.valueAsNumber}})}/></label>
  }
  const price=(key:string,part:keyof Rate,title:string)=><label>{title}
    <input type="number" min="0" step="1" value={policy().prices[key]?.[part]??""} onInput={e=>patch({
      prices:{...policy().prices,[key]:{...policy().prices[key]!,[part]:e.currentTarget.value===""?null:e.currentTarget.valueAsNumber}}})}/>
  </label>
  const groupNames=()=>Object.keys(p.ledger.ledger.groups)
  return <fieldset disabled={busy()} aria-busy={busy()} class="stack formbody">
    <Show when={current}><div class="winner"><b>{name()}</b>
      <span>{number(p.ledger.ledger.accounts[name()]?.spent)} spent · {number(p.ledger.ledger.accounts[name()]?.held)} held</span></div></Show>
    <p>Each request must fit this account and its shared group. Explicit rates here determine ledger charges. Model prices are metadata.</p>
    <div class="formgrid">
      <label>Wallet name<input disabled={!!current} value={name()} onInput={e=>{setName(e.currentTarget.value);check(false)}}/></label>
      <label>Shared budget<select value={policy().group??""} onChange={e=>patch({group:e.currentTarget.value||null})}>
        <option value="">Individual only</option><For each={groupNames()}>{g=><option>{g}</option>}</For>
      </select></label>
      {limit("requests","Requests per window")}{limit("window_ms","Window in ms")}
      {limit("tokens","Tokens per window")}{limit("streams","Open streams")}{limit("budget","Virtual credits")}
      <label>Usage type<select value={policy().usage.kind} onChange={e=>patch({usage:e.currentTarget.value==="fixed"?
        {kind:"fixed",input:12,output:4,reserve_output:4}:{kind:"wire_v1",reserve_output:1024}})}>
        <option value="fixed">Fixed counts</option><option value="wire_v1">Wire bytes ÷ 4</option>
      </select></label>
      <Show when={policy().usage.kind==="fixed"}>{usage("input","Input units")}{usage("output","Output units")}</Show>
      {usage("reserve_output","Output reservation")}
      <For each={["on_failure","on_cancel"] as const}>{key=><label>{key==="on_failure"?"Charge on failure":"Charge on cancellation"}
        <select value={policy()[key]??"none"} onChange={e=>patch({[key]:e.currentTarget.value})}>
          <For each={["none","input","partial","full"]}>{item=><option>{item}</option>}</For>
        </select>
      </label>}</For>
    </div>
    <label class="check"><input type="checkbox" checked={!!policy().limits.refill} onChange={e=>patch({limits:{...policy().limits,refill:e.currentTarget.checked?{every_ms:1000,credits:1}:null}})}/>Refill credits on the provider clock</label>
    <Show when={policy().limits.refill}>{r=><div class="formgrid">
      <label>Refill every ms<input type="number" min="1" value={r().every_ms} onInput={e=>patch({limits:{...policy().limits,refill:{...r(),every_ms:e.currentTarget.valueAsNumber}}})}/></label>
      <label>Refill amount<input type="number" min="1" value={r().credits} onInput={e=>patch({limits:{...policy().limits,refill:{...r(),credits:e.currentTarget.valueAsNumber}}})}/></label>
    </div>}</Show>
    <label class="check"><input type="checkbox" checked={!!policy().cache} onChange={e=>patch({cache:e.currentTarget.checked?{prefix_messages:1,ttl_ms:30000}:null})}/>Cache prompt prefixes</label>
    <Show when={policy().cache}>{r=><div class="formgrid">
      <label>Prefix messages<input type="number" min="1" value={r().prefix_messages} onInput={e=>patch({cache:{...r(),prefix_messages:e.currentTarget.valueAsNumber}})}/></label>
      <label>Cache lifetime in ms<input type="number" min="1" value={r().ttl_ms} onInput={e=>patch({cache:{...r(),ttl_ms:e.currentTarget.valueAsNumber}})}/></label>
    </div>}</Show>
    <div><h3>Rates per unit</h3><small>Missing prices block generation. A zero price is explicitly free. Adding a row starts at one credit per unit.</small></div>
    <div class="entry">
      <select aria-label="Price model" value={target()} onChange={e=>select(e.currentTarget.value)}>
        <For each={p.models}>{m=><option>{modelID(m)}</option>}</For>
      </select>
      <button disabled={!!policy().prices[target()]||!p.models.length} onClick={()=>patch({prices:{...policy().prices,[target()]:{input:1,output:1,cache_read:1,cache_write:1}}})}>Add rate</button>
    </div>
    <For each={Object.keys(policy().prices)}>{key=><div class="run stack tight">
      <div class="pair"><b>{key}</b><button class="bare" aria-label={"Remove rate "+key} onClick={()=>{
        const prices={...policy().prices};delete prices[key];patch({prices})
      }}><Icon name="trash"/></button></div>
      <div class="formgrid">{price(key,"input","Input rate")}{price(key,"output","Output rate")}
        <Show when={policy().cache}>{price(key,"cache_read","Cached read")}{price(key,"cache_write","Cached write")}</Show>
      </div></div>}</For>
    <Show when={conflict()}>{other=><div class="stack tight banner">
      <b>The ledger changed. Compare the saved policy before retrying.</b>
      <pre>{JSON.stringify(other().ledger.policies[name()]??"No active policy",null,2)}</pre>
      <button onClick={()=>p.refresh()}>Load server policy</button>
      <button onClick={()=>{useVersion(other().ledger.revision);showConflict(undefined)}}>Keep draft at r{other().ledger.revision}</button>
    </div>}</Show>
    <Show when={notice()}><div role="status" class="banner">{notice()}</div></Show>
    <Show when={review()} fallback={<div class="cluster">
      <button class="primary" disabled={!name()||!!conflict()} onClick={()=>check(true)}>Review policy</button>
      <Show when={current}><button onClick={()=>void update("invalidate")}>Invalidate cache</button><button onClick={()=>setConfirm("reset")}>Reset wallet</button></Show>
    </div>}>
      <pre>{JSON.stringify(policy(),null,2)}</pre>
      <button class="primary" disabled={busy()} onClick={()=>void update(current?"update":"account")}>Apply policy</button>
    </Show>
    <Show when={confirm()}><div class="banner stack tight">Clear usage and history for this wallet? Shared group balances stay unchanged.
      <div class="cluster"><button onClick={()=>setConfirm("")}>Cancel</button><button onClick={()=>void update("reset")}>Confirm reset</button></div>
    </div></Show>
  </fieldset>
}

function Failures(p:{api:Api;key:TestKey}){
  const [snapshot,{refetch}]=createResource(()=>p.api.get("faults"))
  const [kind,setKind]=createSignal("throttle")
  const [limit,setLimit]=createSignal(2)
  const [wait,setWait]=createSignal(1000)
  const [notice,tell]=createSignal("")
  const ruleID=()=>snapshot()?.policy?.rules.find(r=>r.account===p.key.label&&/^key-\d+$/.test(r.id))?.id??"key-"+p.key.id
  const save=async(clear=false)=>{
    const s=snapshot()
    if(!s||!p.key.label)return
    const id=ruleID()
    const rules=(s.policy?.rules??[]).filter(r=>r.id!==id)
    const priority=Math.max(0,...rules.map(r=>r.priority))+1
    const next=clear?rules:[...rules,{id,priority,kind:kind(),account:p.key.label,limit:limit(),retry_after_ms:wait()}]
    try{
      await p.api.post("faults",{expected:s.revision,policy:next.length?{schema:"antigem.faults/v1",revision:s.revision+1,seed:s.policy?.seed??1,rules:next}:null})
      tell(clear?"Fault removed.":"Fault campaign applied.")
      await refetch()
    }catch(e){tell(errorText(e))}
  }
  return <div class="stack formbody">
    <p>Applies to keys labeled <b>{p.key.label??"unlabeled"}</b>. The new rule gets the highest priority. The matching error runs before normal scenario selection. Publishing restarts campaign counters.</p>
    <Show when={p.key.label} fallback={<p>Rotate with a label before creating a fault.</p>}>
      <label>Failure<select onChange={e=>setKind(e.currentTarget.value)}>
        <For each={["throttle","overload","timeout","invalid_input","auth"]}>{v=><option>{v}</option>}</For></select>
      </label>
      <div class="formgrid">
        <label>Occurrences<input type="number" min="1" value={limit()} onInput={e=>setLimit(e.currentTarget.valueAsNumber)}/></label>
        <label>Retry delay in ms<input type="number" min="0" max="60000" value={wait()} onInput={e=>setWait(e.currentTarget.valueAsNumber)}/></label>
      </div>
      <div class="cluster"><button class="primary" disabled={!snapshot()} onClick={()=>void save()}>Apply fault</button>
      <Show when={snapshot()?.policy?.rules.some(v=>v.id===ruleID())}><button onClick={()=>void save(true)}>Remove fault</button></Show></div>
    </Show>
    <small role="status">{notice()}</small>
  </div>
}
const scopes=["models","generate","debug","store","jobs","tools","mcp","agents","presets","cloud","local","retrieval","media","custom","service"]
type Form={id?:number;label:string;provider:string;ttl:number;scopes:string[];models?:string[];pin:boolean}
const empty=():Form=>({label:"",provider:"",ttl:3600,scopes:["models","generate"],pin:false})
const toggle=(values:string[],name:string)=>values.includes(name)?values.filter(v=>v!==name):[...values,name]

export function KeyEditor(p:Context){
  const [keys,{refetch}]=createResource(()=>p.api.get("keys"))
  const [catalog]=createResource(()=>p.api.get("catalog"))
  const [ledger,{refetch:reload}]=createResource(()=>p.api.get("ledger"))
  const [form,set]=createSignal<Form>(empty())
  const [tab,open]=createSignal("Access")
  const [token,show]=createSignal("")
  const [confirm,ask]=createSignal("")
  const [msg,tell]=createSignal("")
  const [busy,working]=createSignal(false)
  const active=()=>keys()?.keys.find(v=>v.id===form().id)
  const allowed=createMemo(()=>[...new Set(catalog()?.catalog.models.filter(m=>!form().provider||m.provider===form().provider).map(m=>m.id))])
  const patch=(v:Partial<Form>)=>{set(old=>({...old,...v}));ask("")}
  function choose(v?:TestKey){
    set(v?{id:v.id,label:v.label??"",provider:v.provider??"",ttl:Math.max(1,v.ttl_seconds),scopes:v.scopes??scopes.filter(x=>x!=="service"),models:v.models??undefined,pin:!!v.pinned}:empty())
    ask("");tell("");open("Access");show("")
  }
  async function save(revoke=false){
    if(busy())return
    working(true)
    const f=form()
    try{
      if(revoke){
        await p.api.remove("keys/"+f.id)
        choose()
        await refetch()
        tell("Key revoked.")
      }else{
        const options={label:f.label||undefined,provider:f.provider||undefined,ttl_seconds:f.ttl,models:f.models,scopes:f.scopes,pin_catalog:f.pin}
        const res=await p.api.post<{id:number;test:string}>(f.id?"keys/rotate":"keys",f.id?{id:f.id,options}:options)
        const updated=await refetch()
        choose(updated?.keys.find(v=>v.id===res.id))
        show(res.test)
        tell("Key #"+res.id+(f.id?" replaced #"+f.id: " created"))
      }
      await reload()
    }catch(e){tell(errorText(e))}
    finally{ask("");working(false)}
  }
  return <div class="split">
    <Panel title="Active grants" tools={<button class="primary" onClick={()=>choose()}><Icon name="plus"/>New key</button>}>
      <For each={keys()?.keys}>{k=><button class="choice" aria-pressed={form().id===k.id} onClick={()=>choose(k)}>
        <span class="mark"><Icon name="keys"/></span><span><b>#{k.id} · {k.label??"Test key"}</b>
        <small>{k.provider??"All providers"} · {k.models?k.models.length+" models":"All models"}</small></span><Icon name="right"/>
      </button>}</For>
      <small>Only a new credential is displayed. Stored grants are listed by label and ID.</small>
    </Panel>
    <Panel title={active()?"Key #"+form().id:"Issue a test key"}>
      <Show when={msg()}><div class="banner" role="status">{msg()}</div></Show>
      <Show when={token()}><Secret text={token()} hide={()=>show("")}/></Show>
      <Show when={active()}><div class="tabs"><For each={["Access","Quota & pricing","Failures"]}>{key=>
        <button disabled={busy()||ledger.loading} aria-pressed={tab()===key} onClick={()=>{show("");open(key)}}>{key}</button>
      }</For></div></Show>
      <Switch fallback={<div class="stack formbody">
        <div class="formgrid">
          <label>Key label<input type="text" value={form().label} placeholder="integration-ci" onInput={e=>patch({label:e.currentTarget.value})}/></label>
          <label>Lifetime in seconds<input type="number" min="1" max="86400" value={form().ttl} onInput={e=>patch({ttl:e.currentTarget.valueAsNumber})}/></label>
          <label>Provider scope<select value={form().provider} onChange={e=>patch({provider:e.currentTarget.value,models:undefined})}>
            <option value="">All providers</option><For each={["openai","anthropic","gemini"]}>{v=><option>{v}</option>}</For>
          </select></label>
        </div>
        <div class="cluster toggles"><For each={scopes}>{scope=><label><input type="checkbox" checked={form().scopes.includes(scope)} onChange={()=>patch({scopes:scope==="service"?(form().scopes.includes("service")?[]:["service"]):toggle(form().scopes.filter(x=>x!=="service"),scope)})}/>{scope}</label>}</For></div>
        <label class="check"><input type="checkbox" checked={form().pin} onChange={e=>patch({pin:e.currentTarget.checked})}/>Pin catalog revision</label>
        <label class="check"><input type="checkbox" checked={!!form().models} onChange={e=>patch({models:e.currentTarget.checked?[]:undefined})}/>Restrict model IDs</label>
        <Show when={form().models}><div class="cluster toggles"><For each={allowed()}>{v=><label>
          <input type="checkbox" checked={!!form().models?.includes(v)} onChange={()=>patch({models:toggle(form().models??[],v)})}/>{v}</label>
        }</For></div></Show>
        <small>The provider scope is checked first. An empty restricted list hides all models. A pinned grant stays on the selected revision.</small>
        <div class="cluster">
          <Show when={!active()?.until_ms} fallback={<span>Refresh this grant using the issuer.</span>}>
            <button class="primary" disabled={busy()} onClick={()=>form().id?ask("rotation"):void save()}>{form().id?"Rotate key":"Issue key"}</button>
          </Show>
          <Show when={form().id}><button class="destructive" disabled={busy()} onClick={()=>ask("revocation")}>Revoke key</button></Show>
        </div>
        <Show when={confirm()}><div class="banner stack tight"><b>The old credential will stop working immediately.</b>
          <p>Active streams and sessions on this grant will close. Rotation carries the wallet forward without its cache.</p>
          <div class="cluster"><button onClick={()=>ask("")}>Cancel</button><button disabled={busy()} onClick={()=>void save(confirm()==="revocation")}>Confirm {confirm()}</button></div>
        </div></Show>
      </div>}>
        <Match when={tab()==="Quota & pricing"&&active()&&ledger()}>
          <Show when={String(form().id)+"-"+ledger()?.ledger.revision} keyed>
            {_=><Pricing selected={active()!} api={p.api} ledger={ledger()!} models={catalog()?.catalog.models??[]} refresh={async()=>{await reload()}}/>}
          </Show>
        </Match>
        <Match when={tab()==="Failures"&&active()}><Failures api={p.api} key={active()!}/></Match>
      </Switch>
    </Panel>
  </div>
}
