import {For,Index,Show,createSignal} from "solid-js"
import {Doc,Json,obj,list,word,num,withItem,pretty,without} from "./doc"
import {Point,formatValue,ports} from "./flow-layout"
import {Panel} from "./sections"
import {Icon} from "./icons"

const types=["text","integer","boolean","json"]

export function Atom(p:{title:string;value?:Json;refs?:string[];update:(value:Json)=>void}){
  const [error,set]=createSignal("")
  const kind=()=>typeof obj(p.value).ref==="string"?"ref":typeof p.value==="string"?"text":typeof p.value==="number"?"integer":typeof p.value==="boolean"?"boolean":"json"
  const change=(s:string)=>{
    try{p.update(kind()==="text"?s:kind()==="ref"?{ref:s}:JSON.parse(s));set("")}
    catch{set("Enter a complete JSON value.")}
  }
  return <div class="stack tight">
    <div class="pair">
      <b>{p.title}</b>
      <select class="narrow" aria-label={p.title+" type"} value={kind()} onChange={e=>{
        const values:Doc={text:"",integer:0,boolean:true,json:{},ref:{ref:p.refs?.[0]??""}}
        p.update(values[e.currentTarget.value]!)
      }}>
        <For each={p.refs?.length?[...types,"ref"]:types}>{v=><option value={v}>{v==="ref"?"Variable":v}</option>}</For>
      </select>
    </div>
    <Show when={kind()==="ref"} fallback={<Show when={kind()==="boolean"} fallback={
      <textarea aria-label={p.title} rows={2} value={formatValue(p.value)??""} onChange={e=>change(e.currentTarget.value)}/>}>
      <select aria-label={p.title} value={String(p.value)} onChange={e=>change(e.currentTarget.value)}><option>true</option><option>false</option></select>
    </Show>}>
      <select aria-label={p.title} value={word(obj(p.value).ref)} onChange={e=>change(e.currentTarget.value)}><For each={p.refs}>{x=><option>{x}</option>}</For></select>
    </Show>
    <Show when={error()}><small class="bad">{error()}</small></Show>
  </div>
}

export function Variables(p:{flow:Doc;setFlow:(flow:Doc)=>void;primary:boolean;doc:Doc;save:(doc:Doc)=>void}){
  const [id,setID]=createSignal("")
  const [kind,type]=createSignal("text")
  const [target,section]=createSignal("vars")
  const update=()=>{
    const flow={...p.flow,[target()]:{...obj(p.flow[target()]),[id()]:kind()}}
    if(p.primary&&target()==="params"){
      const initial:Doc={integer:0,boolean:true,text:"",json:{}}
      p.save({...p.doc,flows:{...obj(p.doc.flows),main:flow},inputs:{...obj(p.doc.inputs),[id()]:initial[kind()]!}})
    }else p.setFlow(flow)
    setID("")
  }
  return <Panel title="Flow values">
    <label>Output type<select value={word(p.flow.output)} onChange={e=>p.setFlow({...p.flow,output:e.currentTarget.value})}>
      <For each={types}>{t=><option>{t}</option>}</For>
    </select></label>
    <For each={["params","vars"]}>{group=><div class="stack tight">
      <b>{group==="params"?"Parameters":"Variables"}</b>
      <For each={Object.keys(obj(p.flow[group]))} fallback={<small>None declared</small>}>{key=><div class="stack tight">
        <div class="pair"><code>{key} · {word(obj(p.flow[group])[key])}</code>
          <button class="bare" aria-label={"Remove "+key} onClick={()=>{
            const f={...p.flow,[group]:without(obj(p.flow[group]),key)}
            if(p.primary&&group==="params")p.save({...p.doc,flows:{...obj(p.doc.flows),main:f},inputs:without(obj(p.doc.inputs),key)})
            else p.setFlow(f)
          }}><Icon name="trash"/></button></div>
        <Show when={p.primary&&group==="params"}>
          <Atom title={key} value={obj(p.doc.inputs)[key]} update={value=>p.save({...p.doc,inputs:{...obj(p.doc.inputs),[key]:value}})}/>
        </Show>
      </div>}</For>
    </div>}</For>
    <label>Value name<input value={id()} onInput={e=>setID(e.currentTarget.value)}/></label>
    <div class="formgrid">
      <select aria-label="Value role" onChange={e=>section(e.currentTarget.value)}><option value="vars">Variable</option><option value="params">Parameter</option></select>
      <select aria-label="New value type" onChange={e=>type(e.currentTarget.value)}><For each={types}>{t=><option>{t}</option>}</For></select>
    </div>
    <button disabled={!/^[a-zA-Z0-9_-]{1,64}$/.test(id())||id() in obj(p.flow.params)||id() in obj(p.flow.vars)} onClick={update}>Declare value</button>
  </Panel>
}

export function NodeEditor(p:{doc:Doc;flow:Doc;id:string;address:string;point:Point;node:Doc;patch:(c:Doc)=>void;save:(d:Doc)=>void;move:(pos:Point)=>void;rename:(name:string)=>void;remove:()=>void}){
  const locals=()=>Object.keys(obj(p.flow.vars))
  const values=()=>[...locals(),...Object.keys(obj(p.flow.params))]
  const ids=()=>Object.keys(obj(p.flow.nodes))
  const kind=()=>word(p.node.kind)
  const links=()=>obj(p.node.links)
  const fixtures=()=>list(obj(p.doc.fixtures)[p.address])
  const setEvents=(events:Json[])=>p.save({...p.doc,fixtures:{...obj(p.doc.fixtures),[p.address]:events}})
  const [field,change]=createSignal("")
  const [arm,branch]=createSignal("")
  const port=(key:string,title:string,list:string[])=>(
    <label>{title}<select value={word(p.node[key])} onChange={e=>p.patch({[key]:e.currentTarget.value})}>
      <option value="">Select…</option>
      <For each={list}>{n=><option>{n}</option>}</For>
    </select></label>)
  return <Panel title={p.id+" · "+kind()}>
    <label>Node ID<input maxLength={64} value={p.id} onChange={e=>p.rename(e.currentTarget.value)}/></label>
    <Show when={"into" in p.node}>{port("into","Write variable",locals())}</Show>
    <Show when={"field" in p.node}>{port("field","Read variable",values())}</Show>
    <Show when={"value" in p.node}>
      <Atom title="Value" value={p.node.value} refs={values()} update={value=>p.patch({value})}/>
    </Show>
    <Show when={"equals" in p.node}><Atom title="Equals" value={p.node.equals} refs={values()} update={equals=>p.patch({equals})}/></Show>
    <Show when={"ms" in p.node}><label>Wait in ms<input type="number" min="0" value={num(p.node.ms)} onChange={e=>p.patch({ms:e.currentTarget.valueAsNumber})}/></label></Show>
    <Show when={kind()==="loop"}><label>Loop limit<input type="number" min="1" max="1000" value={num(p.node.limit)} onChange={e=>p.patch({limit:e.currentTarget.valueAsNumber})}/></label></Show>
    <Show when={["manual","tool","join"].includes(kind())}><label>Timeout in ms<input type="number" min="1" value={num(p.node.timeout_ms)} onChange={e=>p.patch({timeout_ms:e.currentTarget.valueAsNumber})}/></label></Show>
    <Show when={kind()==="tool"}>
      <label>Fixture tool name<input value={word(p.node.name)} onChange={e=>p.patch({name:e.currentTarget.value})}/></label>
      <For each={Object.keys(obj(p.node.args))}>{key=><div class="stack tight">
        <Atom title={"Argument "+key} value={obj(p.node.args)[key]} refs={values()} update={value=>p.patch({args:{...obj(p.node.args),[key]:value}})}/>
        <button class="bare" onClick={()=>p.patch({args:without(obj(p.node.args),key)})}>Remove argument</button>
      </div>}</For>
      <div class="entry"><input aria-label="Argument name" placeholder="Argument name" value={field()} onInput={e=>change(e.currentTarget.value)}/>
        <button disabled={!field()} onClick={()=>{p.patch({args:{...obj(p.node.args),[field()]:""}});change("")}}>Add</button></div>
    </Show>
    <Show when={kind()==="parallel"}>
      {port("join","Join node",ids().filter(id=>obj(obj(p.flow.nodes)[id]).kind==="join"))}
      <div class="entry"><input aria-label="Branch name" value={arm()} onInput={e=>branch(e.currentTarget.value)}/>
        <button disabled={!arm()||arm() in links()} onClick={()=>{p.patch({links:{...links(),[arm()]:""}});branch("")}}>Add branch</button>
      </div>
    </Show>
    <Show when={kind()==="choose"}>
      <Index each={list(p.node.cases)}>{(v,i)=><div class="run stack tight">
        <label>Port name<input value={word(obj(v()).port)} onChange={e=>{
          const old=word(obj(v()).port),port=e.currentTarget.value
          p.patch({cases:withItem(list(p.node.cases),i,{...obj(v()),port}),links:{...without(links(),old),[port]:links()[old]??""}})
        }}/></label>
        <Atom title={"Case "+(i+1)} value={obj(v()).equals} update={equals=>p.patch({cases:withItem(list(p.node.cases),i,{...obj(v()),equals})})}/>
        <button onClick={()=>p.patch({cases:list(p.node.cases).filter((_,n)=>n!==i),links:without(links(),word(obj(v()).port))})}>Remove case</button>
      </div>}</Index>
      <button onClick={()=>p.patch({cases:[...list(p.node.cases),{port:"option"+(list(p.node.cases).length+1),equals:""}]})}>Add case</button>
    </Show>
    <Show when={kind()==="subflow"}>
      {port("flow","Reusable flow",Object.keys(obj(p.doc.flows)))}
      <For each={Object.keys(obj(obj(obj(p.doc.flows)[word(p.node.flow)]).params))}>{key=>
        <Atom title={"Bind "+key} value={obj(p.node.bind)[key]} refs={values()} update={value=>p.patch({bind:{...obj(p.node.bind),[key]:value}})}/>
      }</For>
    </Show>
    <Show when={kind()==="join"}>
      <div class="stack tight"><h3>Take values from branches</h3>
        <For each={locals()}>{key=><label>{key}
          <select value={word(obj(p.node.take)[key])} onChange={e=>p.patch({take:e.currentTarget.value?{...obj(p.node.take),[key]:e.currentTarget.value}:without(obj(p.node.take),key)})}>
            <option value="">Keep parent</option>
            <For each={Object.keys(obj(obj(Object.values(obj(p.flow.nodes)).find(n=>obj(n).join===p.id)).links))}>{v=><option>{v}</option>}</For>
          </select></label>}</For>
      </div>
    </Show>
    <Show when={["tool","manual"].includes(kind())}>
      <div class="stack tight"><h3>Fixture events</h3>
        <Index each={fixtures()}>{(entry,i)=><div class="run stack tight">
          <Atom title={"Result "+(i+1)} value={obj(entry()).value} update={value=>setEvents(withItem(fixtures(),i,{...obj(entry()),value}))}/>
          <label>Arrival in ms<input type="number" min="0" value={num(obj(entry()).ms)} onChange={e=>setEvents(withItem(fixtures(),i,{...obj(entry()),ms:e.currentTarget.valueAsNumber}))}/></label>
          <button onClick={()=>setEvents(fixtures().filter((_,n)=>n!==i))}>Remove result</button>
        </div>}</Index>
        <button onClick={()=>setEvents([...fixtures(),{value:"",ms:1}])}>Add fixture event</button>
      </div>
    </Show>
    <Show when={ports(p.node).length}>
      <div class="stack tight"><h3>Outgoing links</h3>
        <For each={ports(p.node)}>{key=><div class="entry">
          <label>{key}<select aria-label={"Link "+key} value={word(links()[key])} onChange={e=>p.patch({links:{...links(),[key]:e.currentTarget.value}})}>
            <option value="">Select target…</option>
            <For each={ids()}>{id=><option>{id}</option>}</For>
          </select></label>
          <Show when={kind()==="parallel"}><button class="bare" aria-label={"Remove "+key} onClick={()=>p.patch({links:without(links(),key)})}><Icon name="trash"/></button></Show>
        </div>}</For>
      </div>
    </Show>
    <details><summary>Position and definition</summary>
      <div class="formgrid">
        <label>X<input type="number" value={p.point[0]} onChange={e=>p.move([e.currentTarget.valueAsNumber,p.point[1]])}/></label>
        <label>Y<input type="number" value={p.point[1]} onChange={e=>p.move([p.point[0],e.currentTarget.valueAsNumber])}/></label>
      </div>
      <pre>{pretty(p.node)}</pre>
    </details>
    <button class="destructive" onClick={p.remove}><Icon name="trash"/>Delete node</button>
  </Panel>
}
