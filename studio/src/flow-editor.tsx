import {For,Show,Switch,Match,createMemo,createSignal} from "solid-js"
import {type Dict} from "./service-types"
import {pretty} from "./doc"
import {Icon} from "./icons"
import {label} from "./api"

export type Node=Dict&{kind:string}
export type Fn={input:string;output:string;entry:string;revision:number;nodes:Record<string,Node>}
export type Route={collection:string;operation:string;flow:string;middleware?:string[];status:number}
export type Graph={schema:string;revision:number;routes:Route[];functions:Record<string,Fn>;breakpoints?:string[]}
export const kinds=["parameter","validate","lookup","list","map","calculate","branch","call","loop","parallel","join","transaction","wait","event","return","error"]
export const types=["object","array","integer","text","boolean","json"]
export function blankNode(kind:string,next:string,table:string):Node{
  const input={ref:"input"}
  const values:Record<string,Dict>={
    parameter:{source:"body",value_type:"object"},validate:{value:input,schema:{type:"object"}},lookup:{table,id:"p1"},list:{table},
    map:{fields:{item:input}},calculate:{op:"multiply",left:1,right:2},branch:{op:"eq",left:1,right:2,yes:next,no:next},
    call:{flow:"",value:input},loop:{items:{ref:"input",field:"items",as:"array"},flow:"",limit:8},
    parallel:{lanes:{first:{flow:"",value:input},second:{flow:"",value:input}},join:next},
    join:{of:""},transaction:{op:"create",table,value:input},wait:{ms:100},event:{name:"updated",value:input},
    return:{value:input},error:{status:409,code:"conflict"}
  }
  return {kind,...values[kind],...(!["branch","return","error","parallel"].includes(kind)?{next}:{})}
}
function links(n:Node){
  return ["next","yes","no","join"].filter(k=>typeof n[k]==="string").map(k=>({label:k,to:String(n[k])}))
}
function levels(f:Fn){
  const names=Object.keys(f.nodes)
  const todo=[f.entry],ordered:string[]=[],visited=new Set<string>()
  const level:Record<string,number>=Object.create(null)
  level[f.entry]=0
  while(todo.length){
    const name=todo.shift()!
    if(visited.has(name)||!Object.hasOwn(f.nodes,name))continue
    visited.add(name);ordered.push(name)
    for(const edge of links(f.nodes[name]!)){
      if(!visited.has(edge.to)){level[edge.to]=Math.max(level[edge.to]??0,(level[name]??0)+1);todo.push(edge.to)}
    }
  }
  for(const name of names)if(!visited.has(name)){level[name]=ordered.length;ordered.push(name)}
  const rows=new Map<number,string[]>()
  for(const id of ordered){const n=level[id]??0;if(!rows.has(n))rows.set(n,[]);rows.get(n)!.push(id)}
  const width=Math.max(374,...[...rows.values()].map(r=>r.length*181+20))
  const position:Record<string,{x:number;y:number}>=Object.create(null)
  for(const [n,ids] of rows)ids.forEach((id,i)=>position[id]={x:(width-ids.length*181)/2+i*181+10,y:17+n*97})
  return {ordered,position,width,height:Math.max(1,...rows.keys())*97+103}
}
export function Canvas(p:{fn:Fn;selected:string;changed:string[];stops:string[];choose:(id:string)=>void;toggle:(id:string)=>void}){
  const layout=createMemo(()=>levels(p.fn))
  const [outline,list]=createSignal(false)
  let group!:HTMLDivElement
  function move(e:KeyboardEvent,i:number){
    const keys=["ArrowDown","ArrowRight","ArrowLeft","ArrowUp","Home","End","b"]
    if(!keys.includes(e.key))return
    e.preventDefault()
    const ids=layout().ordered
    if(e.key==="b"){p.toggle(ids[i]!);return}
    const at=e.key==="Home"?0:e.key==="End"?ids.length-1:(ids.length+i+(["ArrowDown","ArrowRight"].includes(e.key)?1:-1))%ids.length
    p.choose(ids[at]!);group.querySelectorAll("button")[at]?.focus()
  }
  return <div class="stack">
    <div class="pair"><b>{layout().ordered.length} nodes</b>
      <button class="bare" onClick={()=>list(!outline())}><Icon name={outline()?"grid":"requests"}/>{outline()?"Use graph":"Use outline"}</button></div>
    <div class="graph-board" classList={{"flow-outline":outline()}}>
      <div ref={group} class={outline()?"stack":"graph-base"} style={outline()?{}:{width:layout().width+"px",height:layout().height+"px"}}>
        <Show when={!outline()}><svg class="graph-edges" width={layout().width} height={layout().height} aria-hidden="true">
          <defs><marker id="flow-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto"><path d="M0 0L10 5L0 10Z" fill="currentColor"/></marker></defs>
          <For each={layout().ordered}>{id=><For each={links(p.fn.nodes[id]!)}>{edge=>{
            const a=()=>layout().position[id]!,b=()=>layout().position[edge.to]
            const x=()=>a().x+80,y=()=>a().y+62,to=()=>b()!.x+80,ty=()=>b()!.y-4
            const mid=()=>(y()+ty())/2
            return <Show when={b()}><g classList={{highlight:p.selected===id||p.selected===edge.to}}>
              <path d={`M${x()} ${y()} C${x()} ${mid()},${to()} ${mid()},${to()} ${ty()}`} fill="none" stroke="currentColor" stroke-width="1.7" marker-end="url(#flow-arrow)"/>
              <Show when={edge.label!=="next"}><text x={(x()+to())/2+4} y={mid()}>{edge.label}</text></Show>
            </g></Show>
          }}</For>}</For>
        </svg></Show>
        <For each={layout().ordered}>{(id,i)=>{
          const node=()=>p.fn.nodes[id]!
          const pos=()=>layout().position[id]!
          const next=()=>links(node()).map(l=>l.label+" → "+l.to).join(" · ")
          return <button class={outline()?"svc-item":"node"} aria-label={"Node "+id} aria-pressed={id===p.selected}
            data-type={node().kind==="transaction"?"tool":node().kind==="error"?"timeout":"condition"}
            classList={{"flow-changed":p.changed.includes(id)}} onClick={()=>p.choose(id)} onKeyDown={e=>move(e,i())}
            style={outline()?{}:{left:pos().x+"px",top:pos().y+"px",width:"161px",height:"62px"}}>
            <span class="node-top">{p.stops.includes(id)?"● ":""}{node().kind}{p.changed.includes(id)?" · edited":""}</span>
            <b>{id}</b><Show when={outline()}><small>{next()||"End"}</small></Show>
          </button>
        }}</For>
      </div>
    </div>
    <small>Arrow keys move between nodes. Press B to toggle a breakpoint.</small>
  </div>
}
type Input={value:unknown;update:(v:unknown)=>void;title:string;names:string[]}
function Expression(p:Input){
  const v=()=>p.value as Dict
  const mode=()=>p.value&&typeof p.value==="object"&&typeof v().ref==="string"?"reference":
    typeof p.value==="number"?"integer":typeof p.value==="boolean"?"boolean":typeof p.value==="string"?"text":"json"
  function change(kind:string){
    p.update(kind==="reference"?{ref:"input"}:kind==="integer"?0:kind==="boolean"?true:kind==="json"?{}:"")
  }
  function field(s:string){p.update(s?{...v(),field:s,as:v().as??"text"}:{ref:v().ref})}
  return <div class="stack flow-expression">
    <div class="cluster"><label class="narrow stretch">{p.title}<select aria-label={p.title+" type"} value={mode()} onChange={e=>change(e.currentTarget.value)}>
      <For each={["reference","integer","text","boolean","json"]}>{t=><option>{t}</option>}</For></select></label>
      <Switch>
        <Match when={mode()==="reference"}><select aria-label={p.title+" reference"} class="stretch client-align" value={String(v().ref)} onChange={e=>p.update({...v(),ref:e.currentTarget.value})}>
          <For each={["input",...p.names]}>{id=><option>{id}</option>}</For></select></Match>
        <Match when={mode()==="integer"}><input type="number" class="stretch client-align" aria-label={p.title+" integer"} value={p.value as number} onChange={e=>p.update(e.currentTarget.valueAsNumber)}/></Match>
        <Match when={mode()==="boolean"}><select class="stretch client-align" aria-label={p.title+" boolean"} value={String(p.value)} onChange={e=>p.update(e.currentTarget.value==="true")}><option>true</option><option>false</option></select></Match>
        <Match when={mode()==="text"}><input class="stretch client-align" aria-label={p.title+" text"} value={String(p.value)} onInput={e=>p.update(e.currentTarget.value)}/></Match>
        <Match when={true}><textarea class="code-input" aria-label={p.title+" JSON"} rows={4} value={pretty(p.value)} onChange={e=>{try{p.update(JSON.parse(e.currentTarget.value))}catch{e.currentTarget.setCustomValidity("Invalid JSON")}}} onInput={e=>e.currentTarget.setCustomValidity("")}/></Match>
      </Switch>
    </div>
    <Show when={mode()==="reference"}>
      <div class="cluster">
        <input class="stretch" aria-label={p.title+" field"} placeholder="Field or whole value" value={String(v().field??"")} onInput={e=>field(e.currentTarget.value)}/>
        <Show when={v().field}><select class="narrow" aria-label={p.title+" field type"} value={String(v().as)} onChange={e=>p.update({...v(),as:e.currentTarget.value})}>
          <For each={types}>{ty=><option>{ty}</option>}</For></select></Show>
      </div>
    </Show>
  </div>
}

export function Inspector(p:{graph:Graph;fn:Fn;node:Node;set:(node:Node)=>void;tables:string[];issue:(s:string)=>void}){
  const fields=()=>Object.keys(p.node).filter(k=>k!=="kind")
  const [name,setName]=createSignal("value")
  const names=()=>Object.keys(p.fn.nodes)
  function update(key:string,v:unknown){
    const node={...p.node,[key]:v}
    if(p.node.kind==="calculate"&&key==="op"){
      if(v==="sum")delete node.right
      else node.right??=1
    }
    if(p.node.kind==="transaction"&&key==="op"){
      if(v==="create")delete node.id
      else node.id??="p1"
      if(v==="delete")delete node.value
      else node.value??={ref:"input"}
    }
    p.set(node)
  }
  function options(key:string){
    if(["next","yes","no","join","of"].includes(key))return names()
    if(key==="table")return p.tables
    if(key==="flow")return Object.keys(p.graph.functions)
    if(key==="source")return ["headers","params","body","query"]
    if(key==="value_type")return types
    if(key==="op")return p.node.kind==="branch"?["eq","ne","lt","lte","gt","gte"]:p.node.kind==="calculate"?["add","subtract","multiply","divide","sum","discount"]:["create","replace","patch","delete"]
    return []
  }
  const map=(field:string)=>p.node[field] as Dict
  function add(k:string){
    if(!/^[a-zA-Z][\w-]{0,63}$/.test(name())||Object.hasOwn(map(k),name())){p.issue("Choose a unique field name.");return}
    update(k,{...map(k),[name()]:k==="lanes"?{flow:"",value:{ref:"input"}}:{ref:"input"}})
  }
  return <div class="stack">
    <For each={fields()}>{key=><Switch>
      <Match when={["left","right","value","items","id","etag","default"].includes(key)}>
        <Expression title={label(key)} value={p.node[key]} update={v=>update(key,v)} names={names()}/>
      </Match>
      <Match when={key==="fields"||key==="lanes"}>
        <For each={Object.keys(map(key))}>{field=>{
          const lane=()=>map(key)[field] as Dict
          const set=(v:unknown)=>update(key,{...map(key),[field]:v})
          return <div class="stack svc-base">
            <Show when={key==="lanes"}><label>{field} function<select value={String(lane().flow)} onChange={e=>set({...lane(),flow:e.currentTarget.value})}>
              <option value="">Choose…</option><For each={Object.keys(p.graph.functions)}>{id=><option>{id}</option>}</For></select></label></Show>
            <Expression title={field} value={key==="lanes"?lane().value:map(key)[field]} update={v=>set(key==="lanes"?{...lane(),value:v}:v)} names={names()}/>
            <button class="bare" onClick={()=>{const items={...map(key)};delete items[field];update(key,items)}}>Remove {field}</button>
          </div>
        }}</For>
        <div class="cluster"><input class="stretch" aria-label="New binding" value={name()} onInput={e=>setName(e.currentTarget.value)}/>
          <button onClick={()=>add(key)}>Add {key==="fields"?"field":"lane"}</button></div>
      </Match>
      <Match when={options(key).length}><label>{label(key)}<select value={String(p.node[key])} onChange={e=>update(key,e.currentTarget.value)}>
        <option value="">Choose…</option><For each={options(key)}>{s=><option>{s}</option>}</For></select></label></Match>
      <Match when={key==="schema"}><label>Validation schema<textarea class="code-input" rows={9} value={pretty(p.node[key])} onChange={e=>{try{update(key,JSON.parse(e.currentTarget.value))}catch{p.issue("Check the validation schema.")}}}/></label></Match>
      <Match when={typeof p.node[key]==="number"}><label>{label(key)}<input type="number" value={Number(p.node[key])} onInput={e=>update(key,e.currentTarget.valueAsNumber)}/></label></Match>
      <Match when={true}><label>{label(key)}<input value={String(p.node[key])} onInput={e=>update(key,e.currentTarget.value)}/></label></Match>
    </Switch>}</For>
    <Show when={p.node.kind==="parameter"&&!Object.hasOwn(p.node,"field")}><button onClick={()=>update("field","id")}>Choose field</button></Show>
    <details class="svc-fold"><summary>Node source</summary><pre>{pretty(p.node)}</pre></details>
  </div>
}
