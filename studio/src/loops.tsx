import {For,Index,Show,createMemo,createSignal} from "solid-js"
import {type AuthorContext,type Sample,type Doc,obj,num,list,word,without,withItem} from "./doc"
import {RawNode} from "./conditions"
import {number,errorText} from "./api"
import {Panel} from "./sections"
import {Icon} from "./icons"

function Repeat(p:{value:Doc;save:(v:Doc)=>void;raw:()=>void;level:number}){
  const body=()=>list(p.value.body)
  const edit=(index:number,patch:Doc)=>p.save({...p.value,body:withItem(body(),index,patch)})
  return <div class="stack repeat">
    <div class="formgrid">
      <label>Iterations · level {p.level}<input min="0" type="number" value={num(p.value.times)} onInput={e=>p.save({...p.value,times:e.currentTarget.valueAsNumber})}/></label>
      <label>Index name<input value={word(p.value.index)} onInput={e=>p.save({...p.value,index:e.currentTarget.value})}/></label>
    </div>
    <Index each={body()}>{(item,i)=>{
      const step=()=>obj(item())
      return <div class="stack tight">
        <Show when={step().repeat&&p.level<6} fallback={
          <Show when={typeof step().text==="string"} fallback={<RawNode value={item()} open={p.raw}/>}>
            <label>Loop text<textarea value={word(step().text)} onInput={e=>edit(i,{text:e.currentTarget.value})}/></label>
          </Show>
        }>
          <Repeat value={obj(step().repeat)} level={p.level+1} save={v=>edit(i,{repeat:v})} raw={p.raw}/>
        </Show>
        <Show when={body().length>1}><button class="bare" onClick={()=>p.save({...p.value,body:body().filter((_,n)=>n!==i)})}>Remove step {i+1}</button></Show>
      </div>
    }}</Index>
    <div class="cluster">
      <button onClick={()=>p.save({...p.value,body:[...body(),{text:"Section\n"}]})}>Add text</button>
      <button disabled={p.level>=6} onClick={()=>p.save({...p.value,body:[...body(),{repeat:{
        times:3,index:"row"+p.level,body:[{text:"Row\n"}]}}]})}>Nest loop</button>
    </div>
  </div>
}
// Bound decimal indices and independent choices without expanding a repeat.
function predict(node:Doc,outer:Record<string,number>={}):[number,number]|undefined{
  const times=num(node.times)
  if(!Number.isSafeInteger(times)||times<0)return
  const scope={...outer,[word(node.index)]:String(Math.max(1,times)).length}
  const size=(text:string):[number,number]|undefined=>{
    let low=0,high=0
    const fixed=text.replace(/\$\{([a-zA-Z_0-9-]+)(?:\.index)?\}/g,(literal:string,key:string)=>{
      if(!Object.hasOwn(scope,key))return literal
      low++;high+=scope[key]!
      return ""
    })
    if(fixed.includes("$"+"{"))return
    const bytes=new TextEncoder().encode(fixed).length
    return [bytes+low,bytes+high]
  }
  let min=0,max=0
  for(const child of list(node.body)){
    const step=obj(child)
    let amount:[number,number]|undefined
    if(step.repeat)amount=predict(obj(step.repeat),scope)
    else if(step.fixed_line){
      const bytes=num(obj(step.fixed_line).bytes_including_lf)
      amount=[bytes,bytes]
    }else if(step.choose||step.rotate){
      const values=step.choose?list(obj(step.choose).options).filter(v=>num(obj(v).weight)>0).map(v=>word(obj(v).text)):list(step.rotate).map(v=>word(v))
      const ranges=values.map(size)
      if(!ranges.length||ranges.some(v=>!v))return
      amount=[Math.min(...ranges.map(v=>v![0])),Math.max(...ranges.map(v=>v![1]))]
    }else if(typeof step.text==="string")amount=size(step.text)
    else if(step.marker)amount=size(word(obj(step.marker).text))
    if(!amount)return
    min+=amount[0];max+=amount[1]
  }
  if(!Number.isSafeInteger(max*times))return
  return [min*times,max*times]
}
export default function Loops(p:AuthorContext){
  const generators=()=>obj(p.document.generators)
  const [selected,select]=createSignal("")
  const [context,profile]=createSignal(8192)
  const [preview,sample]=createSignal<Sample>()
  const [busy,pending]=createSignal(false)
  const [error,warn]=createSignal("")
  const names=()=>Object.keys(generators())
  const name=()=>names().includes(selected())?selected():names()[0]??""
  const current=()=>obj(generators()[name()])
  const limits=()=>obj(p.document.limits)
  const emit=()=>obj(current().emit)
  const estimate=createMemo(()=>{
    if(typeof current().exact_bytes==="number")return [num(current().exact_bytes),num(current().exact_bytes)] as const
    if(current().repeat&&!current().fence&&["utf8_text","markdown","source"].includes(word(current().kind)))return predict(obj(current().repeat))
    return
  })
  const exact=()=>estimate()?.[1]
  const tokens=createMemo(()=>{const n=preview()?.samples.bytes??exact();return n===undefined?undefined:Math.ceil(n/4)})
  const changed=()=>{sample(undefined);warn("")}
  const set=(v:Doc)=>{changed();p.edit({...p.document,generators:{...generators(),[name()]:v}})}
  const create=()=>{
    let n=1
    while("loop"+n in generators())n++
    const key="loop"+n
    const config={kind:"utf8_text",repeat:{index:"row",times:100,body:[{text:"Entry $"+"{row}\n"}]},
      emit:{target_chunk_bytes:1024,tick_ms:0,split:"utf8"}}
    p.edit({...p.document,generators:{...generators(),[key]:config}})
    select(key);changed()
  }
  const use=()=>{
    const rules=list(p.document.rules)
    const rule=without(obj(rules[p.index]),"sequence","selection","exhaustion")
    p.edit({...p.document,rules:withItem(rules,p.index,{...rule,actions:[{generate:name()},{finish:"stop"}]})})
    p.go("Rules")
  }
  const request=async()=>{
    const doc=p.document
    const target=name()
    pending(true);warn("")
    try{
      const result=await p.api.post<Sample>("editor",{action:"sample",document:doc,name:target})
      if(doc===p.document&&target===name())sample(result)
    }catch(e){warn(errorText(e))}
    finally{pending(false)}
  }
  function speed(key:string,title:string,def:number){
    return <label>{title}<input type="number" value={num(emit()[key],def)}
      onInput={e=>set({...current(),emit:{...emit(),[key]:e.currentTarget.valueAsNumber}})}/></label>
  }
  function budget(key:string,title:string,def:number){
    return <label>{title}<input type="number" value={num(limits()[key],def)}
      onInput={e=>{changed();p.edit({...p.document,limits:{...limits(),[key]:e.currentTarget.valueAsNumber}})}}/></label>
  }
  return <div class="split">
    <div class="stack">
      <Panel title="Generators" tools={<button onClick={create}><Icon name="plus"/>New loop</button>}>
        <For each={names()} fallback={<p>Start with a small repeated block or load the 1 GiB example.</p>}>{id=>
          <button class="choice" aria-pressed={id===name()} onClick={()=>{select(id);changed()}}><Icon name="runs"/><b>{id}</b></button>
        }</For>
        <Show when={p.document.driver}><h3>History policy</h3>
          <label>Strategy<select value={word(obj(obj(p.document.driver).history).strategy)} onChange={e=>{
            const driver=obj(p.document.driver)
            p.edit({...p.document,driver:{...driver,history:{...obj(driver.history),strategy:e.currentTarget.value}}})
          }}><For each={["rolling","full","summary","retrieval","reference"]}>{v=><option>{v}</option>}</For></select></label>
        </Show>
      </Panel>
      <Show when={name()}><Panel title="Expansion">
        <dl>
          <dt>Predicted bytes</dt><dd>{estimate()&&estimate()![0]!==exact()?number(estimate()![0])+"–":""}{number(exact())}</dd>
          <dt>Approx. pacing</dt><dd>{exact()!==undefined?number(Math.ceil(exact()!/Math.max(4,num(emit().target_chunk_bytes,16384)))*num(emit().tick_ms))+" ms":"—"}</dd>
          <dt>Measured or indexed</dt><dd>{number(preview()?.samples.bytes)}</dd>
          <dt>Est. token ceiling</dt><dd>{number(tokens())}</dd>
          <dt>Maximum steps</dt><dd>{number(preview()?.preview.maximum_steps)}</dd>
        </dl>
        <label>Context profile<select value={context()} onChange={e=>profile(+e.currentTarget.value)}>
          <For each={[8192,16384,128000,1000000,600000000]}>{n=><option value={n}>{number(n)} units</option>}</For>
        </select></label>
        <Show when={tokens()!==undefined&&(tokens()??0)>context()}><div class="warning">Output alone exceeds this context profile.</div></Show>
        <Show when={(JSON.stringify(current()).match(/"repeat":/g)?.length??0)>1}><div class="banner">Nested repeats multiply the number of actions. Check the step limit.</div></Show>
        <p>Each sample is bounded. Variable-length recipes can require a background scan.</p>
        <button class="primary" disabled={busy()} onClick={()=>void request()}>{busy()?"Sampling…":"Sample three regions"}</button>
        <Show when={error()}><div class="warning" role="alert">{error()}</div></Show>
      </Panel></Show>
    </div>
    <div class="stack">
      <Show when={preview()}>{v=><Panel title="Sampled output">
        <small>{v().samples.method} · {number(v().samples.read)} bytes examined</small>
        <For each={v().samples.regions}>{(r,i)=><div class="stack tight">
          <b>{["Start","Middle","End"][i()]} · byte {number(r.offset)}</b>
          <pre>{r.text}</pre>
          <Show when={r.elided}><small>Middle of the selected line omitted.</small></Show>
        </div>}</For>
      </Panel>}</Show>
      <Show when={name()}><Panel title={"Edit "+name()}>
        <div class="formgrid">
          {speed("target_chunk_bytes","Target chunk bytes",16384)}
          {speed("tick_ms","Delay per chunk in ms",0)}
          {budget("payload_bytes_per_reply","Maximum bytes",67108864)}
          {budget("loop_steps_per_reply","Maximum steps",1000000)}
        </div>
        <Show when={current().repeat} fallback={<RawNode value={current()} open={()=>p.go("JSON")}/>}>
          <Repeat level={1} value={obj(current().repeat)} save={repeat=>set({...current(),repeat})} raw={()=>p.go("JSON")}/>
        </Show>
        <button onClick={use}>Use in {word(obj(list(p.document.rules)[p.index]).id,"selected rule")}</button>
      </Panel></Show>
    </div>
  </div>
}
