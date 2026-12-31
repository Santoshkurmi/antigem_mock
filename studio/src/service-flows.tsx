import {For,Index,Show,Switch,Match,createSignal,createMemo,createEffect,onMount} from "solid-js"
import {type Api,download,every,label} from "./api"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {Panel} from "./sections"
import {type Task,type Dict,type Profile,type Project} from "./service-types"
import {Canvas,Inspector,blankNode,kinds,types,type Graph,type Fn,type Node,type Route} from "./flow-editor"
import "./flow-editor.css"

type Props={api:Api;project:Project;profile:Profile;expected:number;work:Task;issue:(s:string)=>void;say:(s:string)=>void;
  apply:(v:Graph)=>void;starter:()=>void;busy:boolean;stale:boolean}
type Report={project:Project;plan:{digest:string;revision:number;effects:Dict;functions:Dict};
  routes:{method:string;path:string;collection:string;operation:string}[];changes:{field:string;op:string;before:string;after:string}[]}
type Trace={id:string;steps:number;state:string;elapsed_ms:number;paused?:{at:string;index:number;variables:Dict};
  trace:{id:string;kind:string;lane?:string;value?:unknown;at_ms:number}[];answer?:{status:number;body:unknown};events:Dict[];changes:Dict[]}
type Receipt={id:number;run:string;flow:string;workflow_revision:number;wait_ms:number;state?:string;status?:number;staged:number}
type Board={pending:Receipt[];history:Receipt[]}
type Mode="Graph"|"Debug"|"Changes"|"Running"
const sample={method:"POST",path:"/api/orders",tenant:"default",actor:"buyer",
  body:{items:[{id:"p1",quantity:1},{id:"p3",quantity:1}],coupon:"SAVE20"}}
const valid=(s:string)=>/^[a-zA-Z][a-zA-Z0-9_-]{0,63}$/.test(s)&&!["input","prototype","constructor"].includes(s)

export default function Flows(p:Props){
  const [page,open]=createSignal<Mode>("Graph")
  const [name,choose]=createSignal("checkout")
  const [selected,pick]=createSignal("")
  const [buffer,edit]=createSignal<Node>()
  const [previous,history]=createSignal<Graph[]>([])
  const [base,pin]=createSignal<Graph>()
  const [status,board]=createSignal<Board>()
  const [report,show]=createSignal<Report>()
  const [trace,result]=createSignal<Trace>()
  const [input,body]=createSignal(pretty({...sample,path:"/"+(p.profile.database?.mount??"api")+"/orders"}))
  const [newNode,rename]=createSignal("delay")
  const [kind,newKind]=createSignal("wait")
  const [newFlow,title]=createSignal("transform")
  const [restore,target]=createSignal(0)
  const [detail,inspect]=createSignal(0)
  const [binding,routeIndex]=createSignal(0)
  const [table,selectTable]=createSignal(Object.keys(p.profile.database?.collections??{})[0]??"")
  const [operation,method]=createSignal("get")
  const [handler,callName]=createSignal("loadItem")
  const [mid,order]=createSignal("")
  const graph=()=>p.profile.workflows!
  const names=()=>Object.keys(graph()?.functions??{})
  const id=()=>names().includes(name())?name():names()[0]!
  const fn=()=>(graph()?.functions[id()])!
  const nodeId=()=>Object.hasOwn(fn()?.nodes??{},selected())?selected():(fn()?.entry??"")
  const key=()=>"flows."+p.project.id+"."+p.profile.id
  const versions=createMemo(()=>previous().filter(v=>v.functions[id()]))
  const baseline=()=>base()??graph()
  const modified=createMemo(()=>Object.keys(fn()?.nodes??{}).filter(k=>pretty(fn()?.nodes[k])!==pretty(baseline()?.functions?.[id()]?.nodes[k])))
  const stops=()=>graph()?.breakpoints?.filter(v=>v.startsWith(id()+".")).map(v=>v.slice(id().length+1))??[]
  const changed=()=>pretty(buffer())!==pretty(fn()?.nodes[nodeId()])
  const task=<T,>(action:string,params:Dict)=>p.api.post<T>("services",{action,expected:p.expected,service:p.profile.id,project:p.project,...params})
  const waiting=async()=>board(await p.api.post<Board>("services",{action:"flow_status"}))
  const snapshot=(before:Graph)=>{
    const versions=[structuredClone(before),...previous()].slice(0,24)
    history(versions);p.api.drafts.set(key(),{versions,base:baseline()});target(0)
  }
  function baselineFrom(value:Graph){
    const checked=structuredClone(value)
    pin(checked)
    p.api.drafts.set(key(),{versions:previous(),base:checked})
    show(undefined)
  }
  onMount(()=>{
    const saved=p.api.drafts.get(key()) as {versions:Graph[];base:Graph}|undefined
    history(saved?.versions??[])
    if(graph())baselineFrom(saved?.base??graph())
  })
  every(1000,()=>{if(page()==="Running")void waiting().catch(()=>p.issue("Unable to refresh pending transactions."))})
  createEffect(()=>{
    const v=fn()?.nodes[nodeId()]
    edit(v?structuredClone(v):undefined)
    result(undefined);show(undefined)
  })
  createEffect(()=>order(graph()?.routes[binding()]?.middleware?.join(", ")??""))
  function mutate(next:(g:Graph,f:Fn)=>void,touch=true){
    const prev=graph(),g=structuredClone(prev),f=g.functions[id()]
    if(!f||p.stale||p.busy)return
    next(g,f);g.revision++
    if(touch)f.revision++
    snapshot(prev);p.apply(g);show(undefined);result(undefined)
  }
  function toggle(node:string){
    const key=id()+"."+node
    mutate(g=>{const list=new Set(g.breakpoints??[]);if(list.has(key))list.delete(key);else list.add(key);g.breakpoints=[...list].sort()},false)
    pick(node)
  }
  function apply(){
    if(!buffer())return
    mutate((_,f)=>{f.nodes[nodeId()]=structuredClone(buffer()!)})
    p.say("Node updated in the draft. Check the graph before activating.")
  }
  function add(){
    const next=newNode()
    if(!valid(next)||Object.hasOwn(fn().nodes,next)){p.issue("Choose a unique node ID.");return}
    const selected=nodeId()
    mutate((_,f)=>{
      const from=f.nodes[selected]!
      const before=String(from.next??selected)
      f.nodes[next]=blankNode(kind(),before,Object.keys(p.profile.database!.collections)[0]??"")
      if(typeof from.next==="string")from.next=next
      else if(f.entry===selected)f.entry=next
    })
    pick(next);rename("step"+(Object.keys(fn().nodes).length+1))
  }
  function addFn(){
    const next=newFlow()
    if(!valid(next)||Object.hasOwn(graph().functions,next)){p.issue("Choose a unique function ID.");return}
    mutate(g=>{g.functions[next]={revision:1,input:"object",output:"object",entry:"reply",nodes:{reply:blankNode("return","","")}}},false)
    choose(next);pick("")
  }
  async function scaffold(){
    const response=await task<Report>("flow_scaffold",{})
    const next=response.project.services.find(s=>s.id===p.profile.id)!.workflows!
    p.apply(next);history([]);baselineFrom(next);show(response)
    p.say("Generated catalog and checkout flows. Your schema and seeds are unchanged.")
  }
  function builder(){
    return <details class="svc-fold"><summary>Generate a route flow</summary>
      <div class="stack">
        <div class="two"><label>Flow table<select value={table()} onChange={e=>selectTable(e.currentTarget.value)}>
          <For each={Object.keys(p.profile.database?.collections??{})}>{s=><option>{s}</option>}</For>
        </select></label>
        <label>Flow operation<select value={operation()} onChange={e=>method(e.currentTarget.value)}>
          <For each={["list","get","create","patch","replace","delete"]}>{s=><option>{s}</option>}</For>
        </select></label></div>
        <label>Handler ID<input value={handler()} onInput={e=>callName(e.currentTarget.value)}/></label>
        <button disabled={p.busy||p.stale||changed()} onClick={()=>void p.work(async()=>{
          const response=await task<Report>("flow_scaffold",{route:{collection:table(),operation:operation(),flow:handler()}})
          const next=response.project.services.find(s=>s.id===p.profile.id)!.workflows!
          if(graph())snapshot(graph())
          else baselineFrom(next)
          p.apply(next);choose(handler());pick("");routeIndex(next.routes.length-1)
          const entry=response.routes.find(r=>r.collection===table()&&r.operation===operation())
          if(entry)body(pretty({method:entry.method,path:entry.path.replace("{id}","p1"),tenant:"default",actor:"buyer",
            ...(["POST","PATCH","PUT"].includes(entry.method)?{body:{}}:{})}))
          p.say("Added "+handler()+" to the draft.")
        })}>Generate handler</button>
      </div>
    </details>
  }
  async function review(){
    const r=await task<Report>("flow_edit",{baseline:baseline()})
    show(r);p.say("Compiled "+Object.keys(r.plan.functions).length+" functions and "+r.routes.length+" generated routes.")
    return r
  }
  function changePage(next:Mode){
    if(changed()){p.issue("Apply or discard the node edits before switching views.");return}
    p.issue("");open(next)
    if(next==="Changes")void p.work(async()=>{await review()})
    if(next==="Running")void p.work(async()=>{await waiting()})
  }
  function debug(controls:Dict={}){
    void p.work(async()=>{
      const reply=await task<Trace>("flow_debug",{sample:JSON.parse(input()),controls})
      result(reply);inspect(Math.max(0,reply.trace.length-1))
    })
  }
  function restoreFn(){
    const saved=versions()[restore()]?.functions[id()]
    if(!saved)return
    mutate((g,f)=>{g.functions[id()]={...structuredClone(saved),revision:f.revision+1}},false)
    pick("");p.say("Restored the earlier function as a new draft revision. Undo keeps the newer version available.")
  }
  function route(change:Partial<Route>){
    mutate(g=>{g.routes[binding()]={...g.routes[binding()]!,...change}},false)
  }
  function setContract(delta:Partial<Fn>){mutate((_,f)=>Object.assign(f,delta))}
  return <Show when={p.profile.workflows} fallback={
    <Panel title="Create a service flow">
      <p>Use a seeded shop to calculate an order, reserve stock and emit one event. All steps are editable.</p>
      <div class="cluster">
        <button class="primary" onClick={p.starter}>Load flow shop</button>
        <Show when={p.profile.database}><button onClick={()=>void p.work(scaffold)}>Add checkout to this schema</button></Show>
      </div>
      <Show when={p.profile.database}>{builder()}</Show>
      <small>The schema starter needs products with price and stock, and orders with items, coupon and total_cents.</small>
    </Panel>}>
    <div class="stack flow-main">
      <div class="svc-strip">
        <div class="cluster"><div class="svc-emblem"><Icon name="providers"/></div><div>
          <b>Service flows</b><small>{p.profile.id} · Draft v{graph().revision} · {graph().routes.length} routes</small>
        </div></div>
        <div class="svc-switch"><For each={["Graph","Debug","Changes","Running"] as Mode[]}>{v=>
          <button aria-pressed={page()===v} onClick={()=>changePage(v)}>{v}</button>}</For></div>
        <button disabled={p.busy||changed()} onClick={()=>void p.work(async()=>{await review()})}><Icon name="check"/>Check graph</button>
      </div>
      <Switch>
        <Match when={page()==="Graph"}>
          <div class="flow-columns">
            <Panel title="Functions" tools={<span class="tag">v{fn().revision}</span>}>
              <div class="cluster">
                <label class="stretch">Function<select value={id()} disabled={changed()} onChange={e=>{choose(e.currentTarget.value);pick("");target(0)}}>
                  <For each={names()}>{s=><option>{s}</option>}</For></select></label>
                <div class="tag client-align">{fn().input} → {fn().output}</div>
              </div>
              <Canvas fn={fn()} selected={nodeId()} changed={modified()} stops={stops()}
                choose={id=>{if(!changed())pick(id);else p.issue("Apply or discard the node edits first.")}} toggle={v=>{if(!changed())toggle(v)}}/>
              <details class="svc-fold"><summary>Add a node</summary><div class="stack">
                <div class="two">
                  <label>New node ID<input value={newNode()} onInput={e=>rename(e.currentTarget.value)}/></label>
                  <label>New node kind<select value={kind()} onChange={e=>newKind(e.currentTarget.value)}><For each={kinds}>{k=><option>{k}</option>}</For></select></label>
                </div>
                <button disabled={changed()} onClick={add}>Insert node</button>
                <small>Insert after a step with one next link. For branches, select the destination in the node inspector.</small>
              </div></details>
              <details class="svc-fold"><summary>Functions and contracts</summary><div class="stack">
                <div class="two"><For each={["input","output"] as const}>{field=><label>Function {field}<select value={fn()[field]} onChange={e=>setContract({[field]:e.currentTarget.value})}>
                  <For each={types}>{t=><option>{t}</option>}</For></select></label>}</For></div>
                <div class="cluster"><input aria-label="New function ID" class="stretch" value={newFlow()} onInput={e=>title(e.currentTarget.value)}/>
                  <button onClick={addFn}>Add function</button></div>
                <Show when={versions().length}><label>Earlier revision<select value={restore()} onChange={e=>target(Number(e.currentTarget.value))}>
                  <Index each={versions()}>{(v,i)=><option value={i}>Draft v{v().revision} · {id()} v{v().functions[id()]!.revision}</option>}</Index></select></label>
                  <button onClick={restoreFn}>Restore function</button></Show>
              </div></details>
            </Panel>
            <div class="stack">
              <Show when={buffer()}>{node=><Panel title={nodeId()} tools={<span class="tag">{node().kind}</span>}>
                <div class="cluster">
                  <button aria-pressed={stops().includes(nodeId())} disabled={changed()} onClick={()=>toggle(nodeId())}>
                    <Icon name="pause"/>{stops().includes(nodeId())?"Clear breakpoint":"Set breakpoint"}</button>
                  <button disabled={changed()||fn().entry===nodeId()} onClick={()=>setContract({entry:nodeId()})}>Make entry</button>
                </div>
                <Inspector fn={fn()} graph={graph()} node={node()} set={edit} tables={Object.keys(p.profile.database?.collections??{})} issue={p.issue}/>
                <div class="cluster">
                  <button class="primary" disabled={!changed()||p.stale} onClick={apply}>Apply node</button>
                  <button disabled={!changed()} onClick={()=>edit(structuredClone(fn().nodes[nodeId()]!))}>Discard edits</button>
                  <button class="destructive" disabled={changed()||fn().entry===nodeId()} onClick={()=>{
                    const old=nodeId()
                    mutate((g,f)=>{delete f.nodes[old];g.breakpoints=g.breakpoints?.filter(s=>s!==id()+"."+old)})
                    pick("")
                  }}>Delete node</button>
                </div>
              </Panel>}</Show>
              <Panel title="Route and middleware">
                {builder()}
                <label>Generated operation<select value={binding()} onChange={e=>routeIndex(Number(e.currentTarget.value))}>
                  <Index each={graph().routes}>{(v,i)=><option value={i}>{v().operation} · {v().collection}</option>}</Index></select></label>
                <div class="two"><label>Handler<select value={graph().routes[binding()]?.flow} onChange={e=>route({flow:e.currentTarget.value})}>
                  <For each={names()}>{id=><option>{id}</option>}</For></select></label>
                  <label>Success status<input type="number" min={200} max={299} value={graph().routes[binding()]?.status} onChange={e=>route({status:e.currentTarget.valueAsNumber})}/></label></div>
                <div class="cluster"><label class="stretch">Middleware in order<input value={mid()} onInput={e=>order(e.currentTarget.value)}/></label>
                  <button class="client-align" onClick={()=>route({middleware:mid().split(",").map(s=>s.trim()).filter(Boolean)})}>Apply order</button></div>
                <div class="svc-flow"><For each={[...graph().routes[binding()]?.middleware??[],graph().routes[binding()]?.flow]}>{s=><span>{s}</span>}</For></div>
              </Panel>
            </div>
          </div>
        </Match>
        <Match when={page()==="Debug"}>
          <div class="two">
            <Panel title="Seeded request" tools={<span class="badge">No commit</span>}>
              <textarea class="code-input" rows={13} aria-label="Flow sample" value={input()} onInput={e=>{body(e.currentTarget.value);result(undefined)}}/>
              <div class="cluster">
                <button class="primary" disabled={p.busy} onClick={()=>debug({after:(trace()?.paused?.index??-1)+1})}>
                  <Icon name="play"/>{trace()?.paused?"Continue":"Run flow"}</button>
                <button disabled={p.busy} onClick={()=>debug({steps:(trace()?.steps??0)+1,ignore_breakpoints:true})}>Step</button>
                <button onClick={()=>result(undefined)}>Reset trace</button>
              </div>
              <small>Each action replays the same draft and seeds. Breakpoints pause before the selected node.</small>
              <Show when={trace()?.paused}>{pause=><div class="stack">
                <b>Paused at {pause().at}</b>
                <pre aria-label="Masked variables">{pretty(pause().variables)}</pre>
                <button onClick={()=>debug({cancel_at:pause().at,ignore_breakpoints:true})}>Cancel at this node</button>
              </div>}</Show>
            </Panel>
            <Panel title="Execution trace" tools={<span class="tag">{trace()?.state??"Ready"}</span>}>
              <Show when={trace()} fallback={<div class="svc-empty"><Icon name="play" size={24}/><b>Run the sample to inspect each step</b></div>}>{r=><>
                <div class="cluster"><b>{r().steps} steps</b><span class="tag">{r().elapsed_ms} ms simulated</span><small>{r().changes.length} staged changes</small></div>
                <Show when={r().answer}>{answer=><div class="stack"><b>HTTP {answer().status}</b>
                  <pre aria-label="Flow response">{pretty(answer().body)}</pre></div>}</Show>
                <Show when={r().events.length}><details><summary>Proposed events</summary><pre>{pretty(r().events)}</pre></details></Show>
                <div class="client-outcomes">
                  <Index each={r().trace}>{(entry,i)=><button class="svc-item" aria-pressed={detail()===i} onClick={()=>inspect(i)}>
                    <small>{i+1}</small><code>{entry().id}</code><span class="tag">{entry().kind}</span>
                  </button>}</Index>
                </div>
                <Show when={r().trace[detail()]}>{t=><pre>{pretty(t())}</pre>}</Show>
              </>}</Show>
            </Panel>
          </div>
        </Match>
        <Match when={page()==="Changes"}>
          <Panel title="Compare drafts" tools={<button onClick={()=>baselineFrom(graph())}>Set baseline</button>}>
            <Show when={report()} fallback={<p>Use Check graph to refresh the comparison.</p>}>{r=><>
              <div class="cluster"><code>{r().plan.digest}</code><button onClick={()=>download("flow-edits.json",{digest:r().plan.digest,changes:r().changes})}>Export edit log</button></div>
              <For each={r().changes} fallback={<p>No changes from the baseline.</p>}>{v=><div class="client-record"><code>{v.field}</code><span class="tag">{label(v.op)}</span></div>}</For>
              <details><summary>Side-by-side source</summary><div class="two"><pre>{pretty(baseline())}</pre><pre>{pretty(graph())}</pre></div></details>
              <details><summary>Reads, writes and generated routes</summary><pre>{pretty({effects:r().plan.effects,routes:r().routes})}</pre></details>
            </>}</Show>
          </Panel>
        </Match>
        <Match when={page()==="Running"}>
          <Panel title="Pending transactions" tools={<button onClick={()=>void waiting()}>Refresh runs</button>}>
            <For each={status()?.pending} fallback={<p>No waiting transactions.</p>}>{r=><div class="client-record"><code>#{r.id} · {r.run} · {r.flow} v{r.workflow_revision}</code>
              <small>{r.staged} changes · {r.wait_ms} ms</small>
              <button class="destructive" onClick={()=>void p.work(async()=>{await p.api.post("services",{action:"flow_cancel",expected:p.expected,id:r.id});await waiting()})}>Cancel #{r.id}</button></div>}</For>
            <For each={status()?.history.toReversed()}>{r=><div class="client-record"><code>#{r.id} · {r.run} · {r.flow} v{r.workflow_revision}</code>
              <b>{r.state} · HTTP {r.status}</b></div>}</For>
          </Panel>
        </Match>
      </Switch>
    </div>
  </Show>
}
