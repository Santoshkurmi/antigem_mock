import {For,Index,Show,createSignal} from "solid-js"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {blank,methods,type Dict,type Endpoint,type Profile,type Rule} from "./service-types"

type Edit=(change:(s:Profile,r:Endpoint)=>void)=>void
export type EditorProps={
  service:Profile;route:Endpoint;change:Edit;select:(n:number)=>void;issue:(message:string)=>void
}
function literal(value:string):unknown{
  try{return JSON.parse(value)}catch{return value}
}
function short(rule:Rule){
  const when=rule.when
  if(!when)return "Otherwise"
  if(when.field)return String(when.field)+" "+Object.keys(when).filter(k=>k!=="field"&&k!=="capture"&&k!=="select")[0]+" "+String(Object.values(when)[1])
  if(when.all instanceof Array)return "All "+when.all.length+" conditions"
  if(when.any instanceof Array)return "Any of "+when.any.length+" conditions"
  return "Negated condition"
}
function JsonField(p:{name:string;value:unknown;rows?:number;apply:(value:unknown)=>void;issue:(message:string)=>void}){
  return <label>{p.name}<textarea class="code-input" spellcheck={false} rows={p.rows??5} value={pretty(p.value)}
    onChange={e=>{
      try{p.apply(JSON.parse(e.currentTarget.value))}
      catch{p.issue("Check the JSON in "+p.name+". Your last valid edit is still available.")}
    }}/></label>
}
export function Bindings(p:EditorProps){
  const [alias,setAlias]=createSignal("")
  const [field,setField]=createSignal("body.")
  function put(){
    if(!/^[a-zA-Z][a-zA-Z0-9_-]{0,63}$/.test(alias())||!field().trim()){p.issue("Enter a binding name and selector.");return}
    p.change((_,r)=>r.extract={...r.extract,[alias()]:field().trim()})
    setAlias("");setField("body.")
  }
  return <div class="stack">
    <div class="svc-fields">
      <label>Binding name<input value={alias()} placeholder="quantity" onInput={e=>setAlias(e.currentTarget.value)}/></label>
      <label>From request<input value={field()} list="sources" onInput={e=>setField(e.currentTarget.value)}/></label>
      <button onClick={put}>Add field</button>
    </div>
    <datalist id="sources"><For each={["path.id","body.quantity","form.name","query.tag[]","header.x-client-locale","filter.price.gte|int","file.photo.width","claim.subject"]}>{s=><option value={s}/>}</For></datalist>
    <Index each={Object.entries(p.route.extract??{})} fallback={<p>No bindings yet. Select a field from the incoming request.</p>}>
      {entry=><div class="svc-fields"><code>{entry()[0]}</code>
        <input aria-label={"Source for "+entry()[0]} value={entry()[1]} onInput={e=>p.change((_,r)=>{r.extract![entry()[0]]=e.currentTarget.value})}/>
        <button onClick={()=>p.change((_,r)=>{delete r.extract![entry()[0]]})}>Remove</button>
      </div>}
    </Index>
    <small>Use [] for repeated values, ? for optional fields and |int for an explicit conversion.</small>
  </div>
}
export function Validation(p:EditorProps){
  const [field,setField]=createSignal("quantity")
  const [type,setType]=createSignal("integer")
  const [required,setRequired]=createSignal(true)
  const [minimum,setMinimum]=createSignal("")
  const definition=()=>p.service.contracts?.[p.route.id]
  function add(){
    const key=field()
    if(!/^[a-z][a-z0-9_-]*$/i.test(key)||["constructor","prototype"].includes(key)){p.issue("Use a simple field name.");return}
    p.change((s,r)=>{
      const config=structuredClone(definition()??{schema:"antigem.contract/v1"})
      const sources=(config.inputs??{}) as Dict
      const body=(sources.body??{type:"object"}) as Dict
      const fields=(body.properties??{}) as Dict
      const names=new Set((body.required as string[]|undefined)??[])
      required()?names.add(key):names.delete(key)
      const schema:Dict={type:type()}
      if(minimum())schema[type()==="string"?"minLength":type()==="array"?"minItems":"minimum"]=Number(minimum())
      s.contracts={...s.contracts,[r.id]:{...config,inputs:{...sources,body:{...body,required:[...names],properties:{...fields,[key]:schema}}}}}
    })
  }
  return <div class="stack">
    <div class="svc-fields"><label>Body field<input value={field()} onInput={e=>setField(e.currentTarget.value)}/></label>
      <label>Type<select value={type()} onChange={e=>setType(e.currentTarget.value)}><For each={["string","integer","number","boolean","array","object"]}>{v=><option>{v}</option>}</For></select></label>
      <label>Minimum<input type="number" value={minimum()} disabled={["object","boolean"].includes(type())} onInput={e=>setMinimum(e.currentTarget.value)}/></label>
    </div>
    <div class="cluster"><label class="svc-check"><input type="checkbox" checked={required()} onChange={e=>setRequired(e.currentTarget.checked)}/>Required</label>
      <button onClick={add}>Set constraint</button>
      <Show when={definition()}><button onClick={()=>p.change((s,r)=>{delete s.contracts![r.id]})}>Remove contract</button></Show>
    </div>
    <JsonField name="Validation contract" value={definition()??{schema:"antigem.contract/v1"}} issue={p.issue} rows={10}
      apply={v=>p.change((s,r)=>s.contracts={...s.contracts,[r.id]:v as Dict})}/>
  </div>
}
export function Branches(p:EditorProps){
  const [focus,setFocus]=createSignal(-1)
  const [name,setName]=createSignal("")
  const [operator,setOperator]=createSignal("eq")
  const [value,setValue]=createSignal("")
  const [reply,setReply]=createSignal("")
  const [status,setStatus]=createSignal(200)
  const rules=()=>p.service.behaviors?.[p.route.id]?.branches??[]
  const selected=()=>rules()[focus()]
  function mutate(fn:(list:Rule[])=>void){
    p.change((s,r)=>{
      const config=s.behaviors?.[r.id]??{branches:[]}
      fn(config.branches)
      s.behaviors={...s.behaviors,[r.id]:config}
      if(!config.branches.length)delete s.behaviors[r.id]
    })
  }
  function add(){
    const n=rules().length
    const rule:Rule={id:"branch"+(n+1),priority:n+1,choices:[{status:status(),encoding:"text",body:reply()}]}
    if(name())rule.when={field:name(),[operator()]:literal(value())}
    mutate(rows=>rows.push(rule))
    setFocus(n)
  }
  return <div class="stack">
    <div class="svc-flow"><span>Request</span><i>→</i><span>{rules().length} branches</span><i>→</i><span>Reply</span></div>
    <Index each={rules()} fallback={<p>The route returns its base fixture. Add a branch to override it.</p>}>
      {(item,i)=><button class="svc-rule" aria-pressed={focus()===i} onClick={()=>setFocus(i)}>
        <b>{item().priority??0}</b><span><strong>{item().id}</strong><small>{short(item())}</small></span>
        <span class="tag">{item().mode??"fixed"}</span><code classList={{"svc-bad":Number(item().choices[0]?.status)>=400}}>{String(item().choices[0]?.status??200)}</code>
      </button>}
    </Index>
    <Show when={selected()}>
      <div class="svc-fields"><label>Branch ID<input value={selected()?.id} onInput={e=>mutate(rows=>{rows[focus()]!.id=e.currentTarget.value})}/></label>
        <label>Priority<input type="number" value={selected()?.priority??0} onInput={e=>mutate(rows=>{rows[focus()]!.priority=Number(e.currentTarget.value)})}/></label>
        <button onClick={()=>{mutate(rows=>rows.splice(focus(),1));setFocus(-1)}}>Remove branch</button>
      </div>
      <JsonField name="Branch condition" value={selected()?.when??null} issue={p.issue} rows={4} apply={v=>mutate(rows=>{rows[focus()]!.when=v as Dict})}/>
      <JsonField name="Branch responses" value={selected()?.choices} issue={p.issue} rows={5}
        apply={v=>{if(!Array.isArray(v)||!v.length||!v.every(x=>x&&typeof x==="object"))throw Error();mutate(rows=>{rows[focus()]!.choices=v as Dict[]})}}/>
    </Show>
    <details class="svc-fold" open={!rules().length}><summary>Add a response branch</summary>
      <div class="stack"><div class="svc-fields">
        <label>When<select value={name()} onChange={e=>setName(e.currentTarget.value)}>
          <option value="">Always</option>
          <For each={["turn","attempt","actor","time_ms","last_rule",...Object.keys(p.route.extract??{}).map(k=>"vars."+k)]}>{v=><option>{v}</option>}</For>
        </select></label>
        <label>Compare<select value={operator()} onChange={e=>setOperator(e.currentTarget.value)}>
          <For each={["eq","ne","gt","gte","lt","lte","contains","regex","present"]}>{v=><option>{v}</option>}</For></select></label>
        <label>Value<input value={value()} onInput={e=>setValue(e.currentTarget.value)}/></label>
      </div><div class="svc-fields"><label>Status<input type="number" value={status()} onInput={e=>setStatus(e.currentTarget.valueAsNumber)}/></label>
        <label>Reply text<input value={reply()} onInput={e=>setReply(e.currentTarget.value)}/></label>
        <button onClick={add}>Add branch</button>
      </div></div>
    </details>
  </div>
}

export function Endpoints(p:EditorProps){
  const [section,setSection]=createSignal("Branches")
  function changeId(value:string){
    p.change((s,r)=>{
      if(value===r.id||!/^[a-zA-Z0-9_-]*$/.test(value)||["__proto__","constructor","prototype"].includes(value))return
      if(s.document?.routes.some(t=>t!==r&&t.id===value)){p.issue("This route ID is already used.");return}
      for(const table of [s.contracts,s.behaviors,s.conditions,s.uploads,s.identity?.routes] as (Dict|undefined)[]){
        if(table&&Object.hasOwn(table,r.id)){table[value]=table[r.id];delete table[r.id]}
      }
      r.id=value
    })
  }
  return <div class="svc-editor stack">
    <div class="svc-route"><label>Method<select value={p.route.method} onChange={e=>p.change((_,r)=>{r.method=e.currentTarget.value})}>
      <For each={methods}>{method=><option>{method}</option>}</For></select></label>
      <label>Endpoint path<input class="svc-path" value={p.route.path} onInput={e=>p.change((_,r)=>{r.path=e.currentTarget.value})}/></label>
      <button onClick={()=>p.change((s,r)=>{
        const n=s.document!.routes.length
        const next=structuredClone(r),suffix="-"+(n+1)
        next.id+=suffix;next.path+=suffix
        s.document!.routes.push(next)
        for(const table of [s.contracts,s.behaviors,s.conditions,s.uploads,s.identity?.routes] as (Dict|undefined)[]){
          if(table&&Object.hasOwn(table,r.id))table[next.id]=structuredClone(table[r.id])
        }
        p.select(n)
      })}><Icon name="copy"/>Clone</button>
    </div>
    <div class="svc-fields"><label>Route ID<input value={p.route.id} onChange={e=>changeId(e.currentTarget.value)}/></label>
      <label>Key label<input value={p.route.auth} onInput={e=>p.change((_,r)=>{r.auth=e.currentTarget.value})}/></label>
      <button onClick={()=>p.change((s,r)=>{
        for(const table of [s.contracts,s.behaviors,s.conditions,s.uploads,s.identity?.routes] as (Dict|undefined)[]){
          if(table&&Object.hasOwn(table,r.id))delete table[r.id]
        }
        s.document!.routes.splice(s.document!.routes.indexOf(r),1);p.select(0)
      })}>Remove</button>
    </div>
    <div class="svc-switch"><For each={["Branches","Fields","Validation","Base reply"]}>{name=>
      <button aria-pressed={section()===name} onClick={()=>setSection(name)}>{name}</button>}</For></div>
    <Show when={section()==="Branches"}><Branches {...p}/></Show>
    <Show when={section()==="Fields"}><Bindings {...p}/></Show>
    <Show when={section()==="Validation"}><Validation {...p}/></Show>
    <Show when={section()==="Base reply"}>
      <Show when={p.service.behaviors?.[p.route.id]}><p>A branch program is active on this route. Remove its branches to return the base reply.</p></Show>
      <div class="svc-fields"><label>Base status<input type="number" value={p.route.response.status} onInput={e=>p.change((_,r)=>{r.response.status=Number(e.currentTarget.value)})}/></label>
        <label>Framing<select value={p.route.response.framing} onChange={e=>p.change((_,r)=>{r.response.framing=e.currentTarget.value})}>
          <For each={["json","array","sse","ndjson","binary","length"]}>{f=><option>{f}</option>}</For>
        </select></label><label>Repeat<input type="number" min="1" max="128" value={p.route.response.repeat??1} onInput={e=>p.change((_,r)=>{r.response.repeat=Number(e.currentTarget.value)})}/></label></div>
      <JsonField name="Response records" value={p.route.response.records} rows={8} issue={p.issue} apply={v=>{if(!Array.isArray(v))throw Error();p.change((_,r)=>{r.response.records=v})}}/>
    </Show>
  </div>
}
export {blank}
