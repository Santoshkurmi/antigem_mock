import {For,Index,Show,createMemo,createSignal} from "solid-js"
import {type Doc,type Json,obj,list,word,pretty,without,withItem} from "./doc"
import {Icon} from "./icons"

const fields=["last_user.text","model","provider","temperature","stream","message_count","messages[0].role","messages[*].text","tools.names","max_output","event","state","turn","attempt","account","actor","time_ms","result.status","native.temperature"]
const ops=["eq","ne","contains","starts_with","ends_with","includes","present","regex","gt","gte","lt","lte","between","in","type"]
const first=():Doc=>({field:"last_user.text",eq:"Hello"})
export function Condition(p:{value:Doc;change:(c:Doc)=>void;drop?:()=>void;probe:(path:string)=>void;depth?:number}){
  const group=createMemo(()=>["all","any","not"].find(x=>x in p.value))
  const children=()=>group()==="not"?[p.value.not!]:list(p.value[group()!])
  const op=()=>ops.find(o=>Object.hasOwn(p.value,o))??"eq"
  const val=()=>p.value[op()]
  const type=()=>Array.isArray(val())?"array":val()===null?"null":typeof val()
  const update=(patch:Doc)=>p.change({...p.value,...patch})
  const setGroup=(a:Json[])=>p.change({[group()!]:group()==="not"?a[0]!:a})
  const [parseError,setError]=createSignal("")
  const changeValue=(v:string)=>{
    try{
      const next:Json=type()==="number"?Number(v):type()==="string"?v:JSON.parse(v)
      if(typeof next==="number"&&!Number.isFinite(next))throw new Error()
      update({[op()]:next})
      setError("")
    }catch{setError("Enter a complete JSON value.")}
  }
  return <div class="predicate stack tight">
    <div class="pair">
      <select aria-label="Condition type" value={group()??"term"} onChange={e=>{
        const choice=e.currentTarget.value
        const old=children()
        if(choice==="term"){p.change(group()?obj(old[0]):p.value);return}
        const members=group()?old:[p.value]
        p.change({[choice]:choice==="not"?(members.length===1?members[0]!:{all:members}):members})
      }}>
        <option value="term">Single condition</option>
        <option value="all">All conditions</option><option value="any">Any condition</option>
        <option value="not">Negate</option>
      </select>
      <Show when={p.drop}><button class="bare" aria-label="Remove condition" onClick={p.drop}><Icon name="trash"/></button></Show>
    </div>
    <Show when={group()} fallback={<>
      <div class="formgrid">
        <label>Field or JSON path<input list="paths" value={word(p.value.field)} onInput={e=>update({field:e.currentTarget.value})}/></label>
        <label>Comparison<select value={op()} onChange={e=>{
          const k=e.currentTarget.value
          const v:Json=k==="present"?true:k==="between"?[0,1]:k==="in"?["Hello"]:["gt","gte","lt","lte"].includes(k)?1:k==="type"?"string":val()??""
          p.change({...without(p.value,op()),[k]:v})
        }}><For each={ops}>{o=><option>{o}</option>}</For></select></label>
        <label>Value type<select value={type()} onChange={e=>{
          const example:Doc={string:"Hello",number:1,boolean:true,array:["example"],null:null}
          update({[op()]:example[e.currentTarget.value]!})
        }}><For each={["string","number","boolean","array","null"]}>{v=><option>{v}</option>}</For></select></label>
        <label>Value<Show when={type()==="boolean"} fallback={
          <input type={type()==="number"?"number":"text"} value={type()==="string"?word(val()):JSON.stringify(val())}
            onChange={e=>changeValue(e.currentTarget.value)}/>}>
          <select value={String(val())} onChange={e=>changeValue(e.currentTarget.value)}><option>true</option><option>false</option></select>
        </Show></label>
        <label>Capture as<input value={word(p.value.capture)} placeholder="Optional" onInput={e=>{
          const v=e.currentTarget.value
          p.change(v?{...p.value,capture:v}:without(p.value,"capture"))
        }}/></label>
        <label>Selection<select value={word(p.value.select,"one")} onChange={e=>update({select:e.currentTarget.value})}>
          <For each={["one","any","all","count"]}>{v=><option>{v}</option>}</For>
        </select></label>
      </div>
      <button class="bare" onClick={()=>p.probe(word(p.value.field))}>Probe this field <Icon name="search"/></button>
      <Show when={parseError()}><small class="bad">{parseError()}</small></Show>
    </>}>
      <Index each={children()}>{(c,i)=><Condition value={obj(c())} depth={(p.depth??0)+1}
        change={next=>setGroup(withItem(children(),i,next))}
        drop={children().length>1?()=>setGroup(children().filter((_,n)=>i!==n)):undefined}
        probe={p.probe}/>}</Index>
      <Show when={group()!=="not"}><div class="cluster">
        <button onClick={()=>setGroup([...children(),first()])}><Icon name="plus"/>Add condition</button>
        <button disabled={(p.depth??0)>=6} onClick={()=>setGroup([...children(),{any:[first()]}])}>Add group</button>
      </div></Show>
    </Show>
  </div>
}
export function FieldList(){return <datalist id="paths"><For each={fields}>{f=><option value={f}/>}</For></datalist>}
export function RawNode(p:{value:Json;open:()=>void}){
  return <div class="stack tight"><small>This node is preserved in source.</small><pre>{pretty(p.value)}</pre>
    <button onClick={p.open}>Edit source</button></div>
}
