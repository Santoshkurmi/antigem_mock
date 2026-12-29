import {For,Show,createMemo,createSignal,onMount,onCleanup} from "solid-js"
import {Failure,download,errorText,label,number} from "./api"
import {Doc,Json,obj,list,num,word,pretty,without,chunks,differences} from "./doc"
import {Icon,Glyph} from "./icons"
import {Context,Panel} from "./sections"
import {Kind,Point,Layout,layout,edge,width,height,kinds,makeNode,emptyFlow,formatValue} from "./flow-layout"
import {NodeEditor,Variables} from "./nodes"
import "./workflow.css"

type Saved={revision:number;document?:Doc}
type Checkpoint={behavior:string;prefix:string;steps:number}
type Event={index:number;actor:string;path:string;kind:string;ms:number;port:string;value:Json}
type Run={disposition:string;result:Json;clock_ms:number;checkpoint:Checkpoint;events:Event[];next?:string;covered:Record<string,number>}
type Analysis={digest:string;warnings:string[];flows:number;nodes:number}
type Comparison={same_behavior:boolean;same_events:boolean;first?:number;left?:Event;right?:Event}
const symbols:Record<Kind,Glyph>={request:"requests",condition:"filter",choose:"scenarios",reply:"sessions",wait:"clock",manual:"edit",tool:"terminal",parallel:"providers",join:"models",assert:"check",timeout:"alert",jump:"arrow",subflow:"box",loop:"runs",end:"stop"}
const clamp=(n:number)=>Math.min(10000,Math.max(0,Math.round(n||0)))
function describe(node:Doc){
  switch(node.kind){
    case "manual":case "join":return word(node.kind)+" · "+num(node.timeout_ms)+" ms"
    case "wait":return "wait · "+num(node.ms)+" ms"
    case "loop":return "repeat ≤ "+num(node.limit)
    case "parallel":return Object.keys(obj(node.links)).length+" branches"
    case "tool":return word(node.name)
    case "subflow":return "call "+word(node.flow)
    case "assert":case "condition":return word(node.field)+" = "+formatValue(node.equals)
    default:return word(node.kind)
  }
}
type Draft={base:Saved;value:Doc;flow:string;selected:string}
export default function Workflow(p:Context){
  const stored=p.api.drafts.get("workflow") as Draft|undefined
  const [base,setBase]=createSignal<Saved>(stored?.base??{revision:0})
  const [doc,setDoc]=createSignal<Doc>(stored?.value??{})
  const [original,baseline]=createSignal<Doc>()
  const [current,flowName]=createSignal(stored?.flow??"main")
  const [selected,select]=createSignal(stored?.selected??"")
  const [kind,setKind]=createSignal<Kind>("reply")
  const [mode,view]=createSignal("Canvas")
  const [clipboard,copy]=createSignal<string[]>([])
  const [undo,past]=createSignal<Doc[]>([])
  const [redo,future]=createSignal<Doc[]>([])
  const [source,type]=createSignal("")
  const [active,trace]=createSignal<Run>()
  const [snapshot,pin]=createSignal<Checkpoint>()
  const [info,check]=createSignal<Analysis>()
  const [comparison,compare]=createSignal<Comparison>()
  const [remote,setRemote]=createSignal<Saved>()
  const [warning,warn]=createSignal("")
  const [message,tell]=createSignal("")
  const [newFlow,setFlowID]=createSignal("")
  const [busy,wait]=createSignal(false)
  const [scale,zoom]=createSignal(1)
  let file!:HTMLInputElement
  let board!:HTMLDivElement
  let toolbar!:HTMLDivElement
  const command=<T,>(body:object)=>p.api.post<T>("graph",body)
  const flows=()=>obj(doc().flows)
  const flow=()=>obj(flows()[current()])
  const nodes=()=>obj(flow().nodes)
  const node=()=>obj(nodes()[selected()])
  const full=(id:string)=>current()+"/"+id
  const address=()=>full(selected())
  const breaks=()=>list(doc().breakpoints)
  const changed=createMemo(()=>differences(base().document??{},doc()))
  const [drag,setDrag]=createSignal<{id:string;at:Point}>()
  const auto=createMemo(()=>layout(flow()))
  const positions=createMemo(()=>{
    const points:Layout={...auto()}
    for(const id of Object.keys(nodes())){
      const pair=list(obj(doc().layout)[full(id)])
      if(pair.length===2)points[id]=[num(pair[0]),num(pair[1])]
    }
    const move=drag()
    if(move)points[move.id]=move.at
    return points
  })
  const area=createMemo(()=>[Math.max(535,...Object.values(positions()).map(point=>point[0]+width+70)),Math.max(500,...Object.values(positions()).map(point=>point[1]+height+50))] as const)
  const order=createMemo(()=>Object.keys(nodes()).sort((a,b)=>(auto()[a]?.[1]??0)-(auto()[b]?.[1]??0)))
  const paths=createMemo(()=>order().flatMap(id=>Object.entries(obj(obj(nodes()[id]).links)).flatMap(([port,v])=>{
    const dest=word(v)
    const from=positions()[id],to=positions()[dest]
    if(!from||!to)return []
    return [{id,port,dest,...edge(from,to)}]
  })))
  function choose(id:string,focus=false){
    select(id)
    if(focus)queueMicrotask(()=>board?.querySelector<HTMLButtonElement>(`button[data-node="${id}"]`)?.focus())
  }
  function switchFlow(name:string){
    flowName(name)
    copy([]);select(word(flow().entry))
    if(board){board.scrollTop=0;board.scrollLeft=0}
  }
  function clear(){
    trace(undefined);compare(undefined);check(undefined);warn("");tell("")
    if(!Object.hasOwn(flows(),current()))flowName("main")
    if(!Object.hasOwn(nodes(),selected()))select(word(flow().entry,Object.keys(nodes())[0]??""))
  }
  function edit(value:Doc){
    past(h=>[...h.slice(-24),doc()]);future([]);setDoc(value);clear()
  }
  function travel(back:boolean){
    const src=back?undo():redo(),value=src.at(-1)
    if(!value)return
    if(back){past(src.slice(0,-1));future([...redo(),doc()])}
    else{future(src.slice(0,-1));past([...undo(),doc()])}
    setDoc(value);clear()
  }
  const setFlow=(f:Doc)=>edit({...doc(),flows:{...flows(),[current()]:f}})
  const setNodes=(n:Doc)=>setFlow({...flow(),nodes:n})
  const patch=(update:Doc)=>setNodes({...nodes(),[selected()]:{...node(),...update}})
  function install(value:Doc){
    setDoc(value);past([]);future([]);switchFlow("main");clear();pin(undefined);baseline(value);view("Canvas")
  }
  async function load(){
    try{
      const saved=await p.api.read<Saved>("graph")
      if(stored){
        if(saved.revision!==base().revision)setRemote(saved)
        baseline(saved.document??doc())
      }else{
        setBase(saved)
        install(saved.document??await command<Doc>({action:"example",name:"join"}))
      }
    }catch(e){warn(errorText(e))}
  }
  onMount(()=>void load())
  onCleanup(()=>{
    if(changed().length&&doc().schema)p.api.drafts.set("workflow",{value:doc(),base:base(),flow:current(),selected:selected()})
    else p.api.drafts.delete("workflow")
  })
  async function run(action:string){
    wait(true);warn("");tell("")
    try{
      const document=doc()
      if(action==="check")check(await command<Analysis>({action,document}))
      else if(action==="save"){
        const saved=await command<{revision:number}>({action,document,expected:base().revision})
        setBase({document,revision:saved.revision});tell("Workflow saved · r"+saved.revision);p.api.drafts.delete("workflow")
      }else if(action==="compare"){
        compare(await command<Comparison>({action,document,compare:original()}))
      }else if(action==="duplicate"){
        const data=await command<{document:Doc;remapped:Record<string,string>}>({action,document,flow:current(),ids:clipboard()})
        edit(data.document);select(Object.values(data.remapped)[0]!);copy([])
        tell("Copied nodes have fresh IDs. Link the copy to a reachable path.")
      }else if(action==="join"||action==="repair"){
        const value=await command<Doc>({action:"example",name:action})
        install(value)
      }else{
        const checkpoint=action==="fork"?snapshot():action==="step"||action==="resume"?active()?.checkpoint:undefined
        const next=await command<Run>({action:"run",document,controls:{checkpoint,
          fork:action==="fork",single_step:action==="step",ignore_breakpoints:action==="all"}})
        trace(next)
        const step=next.next??next.events.at(-1)?.path
        if(step){
          const [name,id]=step.split("/")
          if(name&&id){if(name!==current())switchFlow(name);choose(id)}
        }
      }
    }catch(e){
      if(e instanceof Failure&&e.status===409)setRemote(await p.api.read<Saved>("graph"))
      else warn(errorText(e))
    }finally{wait(false)}
  }
  async function apply(text:string,format="json"){
    try{
      const value=await command<Doc>({action:"parse",source:chunks(text),format})
      edit(value);switchFlow("main");view("Outline")
    }catch(e){warn(errorText(e))}
  }
  function add(){
    let id=kind() as string,n=1
    while(id in nodes())id=kind()+"_"+n++
    const v=makeNode(kind(),Object.keys(obj(flow().vars))[0]??"")
    setNodes({...nodes(),[id]:v});choose(id,true)
  }
  function rename(next:string){
    const prev=selected()
    if(next===prev)return
    if(!/^[A-Za-z0-9_-]{1,64}$/.test(next)||next in nodes()){warn("Choose a unique node ID.");return}
    const changed:Doc=Object.create(null)
    for(const [id,v] of Object.entries(nodes())){
      const update={...obj(v)}
      if(update.links)update.links=Object.fromEntries(Object.entries(obj(update.links)).map(([k,x])=>[k,x===prev?next:x]))
      if(update.join===prev)update.join=next
      changed[id===prev?next:id]=update
    }
    const d:Doc={...doc(),flows:{...flows(),[current()]:{...flow(),entry:flow().entry===prev?next:flow().entry!,nodes:changed}}}
    for(const key of ["fixtures","layout"]){
      const values=obj(d[key])
      if(Object.hasOwn(values,full(prev)))d[key]={...without(values,full(prev)),[full(next)]:values[full(prev)]!}
    }
    d.breakpoints=breaks().map(k=>k===full(prev)?full(next):k)
    edit(d);copy([]);select(next)
  }
  function remove(){
    const changed=without(nodes(),selected())
    const next=Object.keys(changed)[0]??""
    edit({...doc(),flows:{...flows(),[current()]:{...flow(),nodes:changed}},
      layout:without(obj(doc().layout),address()),fixtures:without(obj(doc().fixtures),address()),
      breakpoints:breaks().filter(v=>v!==address())})
    copy([]);choose(next,true)
  }
  function place(id:string,p:Point){
    edit({...doc(),layout:{...obj(doc().layout),[full(id)]:p.map(clamp)}})
  }
  function mark(){
    edit({...doc(),breakpoints:breaks().includes(address())?breaks().filter(k=>k!==address()):[...breaks(),address()]})
  }
  function addFlow(){
    const id=newFlow()
    if(id in flows()||!/^[A-Za-z0-9_-]{1,64}$/.test(id)){warn("Choose a unique flow ID.");return}
    edit({...doc(),flows:{...flows(),[id]:emptyFlow()}})
    switchFlow(id);setFlowID("")
  }
  function key(e:KeyboardEvent,id:string){
    if(e.key==="Delete"){e.preventDefault();select(id);remove();return}
    if(!e.key.startsWith("Arrow"))return
    e.preventDefault()
    const placeBy=16
    if(e.shiftKey){
      const [x,y]=positions()[id]!
      place(id,[x+(e.key==="ArrowLeft"?-placeBy:e.key==="ArrowRight"?placeBy:0),y+(e.key==="ArrowUp"?-placeBy:e.key==="ArrowDown"?placeBy:0)])
      choose(id,true)
    }else{
      const next=order()[order().indexOf(id)+(["ArrowUp","ArrowLeft"].includes(e.key)?-1:1)]
      if(next)choose(next,true)
    }
  }
  let at:Point|undefined,origin:Point
  function pointer(e:PointerEvent,id:string){
    if(e.button!==0||mode()!=="Canvas")return
    const el=e.currentTarget as HTMLButtonElement
    el.setPointerCapture(e.pointerId)
    at=[e.clientX,e.clientY];origin=positions()[id]!
    choose(id)
  }
  function move(e:PointerEvent,id:string){
    const el=e.currentTarget as HTMLButtonElement
    if(!at||!el.hasPointerCapture(e.pointerId))return
    const dx=(e.clientX-at[0])/scale(),dy=(e.clientY-at[1])/scale()
    if(Math.abs(dx)+Math.abs(dy)>3)setDrag({id,at:[clamp(origin[0]+dx),clamp(origin[1]+dy)]})
  }
  function drop(){
    at=undefined
    const last=drag()
    if(last)place(last.id,last.at)
    setDrag(undefined)
  }
  function choosePath(path:string){
    const [f,n]=path.split("/")
    if(f&&n){switchFlow(f);choose(n,true)}
  }
  const hasNode=()=>Object.hasOwn(nodes(),selected())
  return <div class="stack workflow">
    <Show when={doc().schema} fallback={<p>{warning()||"Loading the workflow…"}</p>}>
      <div class="box inset stack tight" ref={toolbar}>
        <div class="pair rail">
          <div class="cluster"><b>{word(doc().id)}</b><span class="tag">r{base().revision}</span><small>{changed().length?"Unsaved draft":"Saved"}</small></div>
          <div class="cluster">
            <button disabled={!undo().length} onClick={()=>travel(true)}>Undo</button>
            <button disabled={!redo().length} onClick={()=>travel(false)}>Redo</button>
            <button onClick={()=>file.click()}>Import</button>
            <input hidden type="file" aria-label="Graph file" accept=".json,.yaml,.yml" ref={file} onChange={async e=>{
              const chosen=file.files?.[0];file.value=""
              if(!chosen)return
              if(chosen.size>850000){warn("Choose a smaller document.");return}
              await apply(await chosen.text(),/\.ya?ml$/i.test(chosen.name)?"yaml":"json")
            }}/>
            <button onClick={()=>download("workflow.graph.json",doc())}>Export graph</button>
            <button class="primary" disabled={busy()||!!remote()||!changed().length} onClick={()=>void run("save")}>Save workflow</button>
          </div>
        </div>
        <div class="pair rail">
          <div class="tabs"><For each={["Canvas","Outline","Source"]}>{item=>
            <button aria-pressed={mode()===item} onClick={()=>{if(item==="Source")type(pretty(doc()));view(item)}}>{item}</button>
          }</For></div>
          <div class="cluster">
            <button onClick={()=>install({schema:"antigem.graph/v1",id:"workflow",budget:{steps:128,ms:60000},flows:{main:emptyFlow()},fixtures:{}})}>New workflow</button>
            <button onClick={()=>void run("join")}>Two-actor join</button><button onClick={()=>void run("repair")}>Repair loop</button></div>
        </div>
      </div>
      <Show when={warning()}><div class="warning" role="alert">{warning()}</div></Show>
      <Show when={message()}><div class="banner" role="status">{message()}</div></Show>
      <Show when={remote()}>{other=><Panel title="Workflow changed on the server">
        <pre>{differences(other().document??{},doc()).join("\n")}</pre>
        <div class="cluster"><button onClick={()=>{setBase(other());install(other().document!);setRemote(undefined)}}>Load server graph</button>
          <button onClick={()=>{setBase(other());setRemote(undefined)}}>Keep graph draft</button></div>
      </Panel>}</Show>
      <Show when={mode()==="Source"} fallback={<>
        <div class="graph-split">
          <div class="stack">
            <section class="box diagram">
              <div class="paneltop">
                <select class="narrow" aria-label="Active flow" value={current()} onChange={e=>switchFlow(e.currentTarget.value)}><For each={Object.keys(flows())}>{key=><option>{key}</option>}</For></select>
                <div class="entry">
                  <select aria-label="Node kind" value={kind()} onChange={e=>setKind(e.currentTarget.value as Kind)}><For each={kinds}>{v=><option>{v}</option>}</For></select>
                  <button onClick={add}><Icon name="plus"/>Node</button>
                </div>
              </div>
              <div class="graph-board" ref={board} classList={{outline:mode()==="Outline"}}>
                <div class="graph-space" style={mode()==="Canvas"?{width:area()[0]*scale()+"px",height:area()[1]*scale()+"px"}:{}}>
                  <div class="graph-base" style={mode()==="Canvas"?{width:area()[0]+"px",height:area()[1]+"px",transform:"scale("+scale()+")"}:{}}>
                    <Show when={mode()==="Canvas"}>
                      <svg class="graph-edges" width={area()[0]} height={area()[1]} aria-hidden="true">
                        <defs><marker id="arrow" viewBox="0 0 10 10" refX="7" refY="5" markerWidth="5" markerHeight="5" orient="auto"><path d="M 0 0 L 10 5 L 0 10 z" fill="currentColor"/></marker></defs>
                        <For each={paths()}>{line=><g classList={{highlight:line.id===selected()||line.dest===selected()}}>
                          <path d={line.path} fill="none" stroke="currentColor" stroke-width="1.65" marker-end="url(#arrow)"/>
                          <Show when={line.port!=="next"}><text x={line.label[0]} y={line.label[1]}>{line.port.slice(0,16)}</text></Show>
                        </g>}</For>
                      </svg>
                    </Show>
                    <For each={order()}>{id=>{
                      const n=()=>obj(nodes()[id])
                      const point=()=>positions()[id]??[0,0]
                      return <button class="node" data-node={id} data-type={word(n().kind)} aria-label={"Node "+id}
                        aria-pressed={selected()===id} style={mode()==="Canvas"?{left:point()[0]+"px",top:point()[1]+"px",width:width+"px",height:height+"px"}:{}}
                        onClick={()=>choose(id)} onKeyDown={e=>key(e,id)} onPointerDown={e=>pointer(e,id)} onPointerMove={e=>move(e,id)}
                        onPointerUp={drop} onPointerCancel={()=>{at=undefined;setDrag(undefined)}}>
                        <span class="node-top"><Icon name={symbols[word(n().kind) as Kind]??"box"} size={14}/>{word(n().kind)}<span class="stretch"/>
                          <Show when={breaks().includes(full(id))}><span class="breakpoint" title="Breakpoint">●</span></Show>
                          <Show when={active()?.events.some(e=>e.path===full(id))}><Icon name="check" size={14}/></Show>
                        </span>
                        <b>{id}</b><small>{describe(n())}</small>
                        <Show when={mode()==="Outline"}><small>{Object.entries(obj(n().links)).map(([k,v])=>k+" → "+v).join(" · ")}</small></Show>
                      </button>
                    }}</For>
                  </div>
                </div>
              </div>
              <div class="paneltop"><div class="cluster">
                <button onClick={()=>edit({...doc(),layout:{}})}>Auto layout</button>
                <button disabled={!hasNode()} onClick={mark}>{breaks().includes(address())?"Remove breakpoint":"Set breakpoint"}</button>
              </div><Show when={mode()==="Canvas"}><select class="narrow" aria-label="Zoom" value={scale()} onChange={e=>zoom(+e.currentTarget.value)}>
                <For each={[.5,.75,1,1.25]}>{n=><option value={n}>{n*100}%</option>}</For></select></Show></div>
            </section>
            <div class="box inset stack tight">
              <div class="cluster">
                <button onClick={()=>void run("check")}>Validate</button>
                <button class="primary" onClick={()=>void run("run")}><Icon name="play"/>Replay</button>
                <button onClick={()=>void run("step")}>Step</button>
                <button disabled={active()?.disposition!=="paused"} onClick={()=>void run("resume")}>Resume</button>
                <button disabled={!active()} onClick={()=>pin(active()?.checkpoint)}>Checkpoint</button>
                <button disabled={!snapshot()} onClick={()=>void run("fork")}>Fork</button>
                <button onClick={()=>baseline(doc())}>Set baseline</button>
                <button disabled={!original()} onClick={()=>void run("compare")}>Compare</button>
              </div>
              <small>Fixture replay only. No real tool is called. Arrow keys select nodes. Shift + arrows move the selected node.</small>
              <Show when={snapshot()}>{c=><small>Checkpoint · {c().steps} steps</small>}</Show>
              <Show when={info()}>{r=><><strong>Valid · {r().nodes} nodes</strong><code class="break">{r().digest}</code>
                <For each={r().warnings}>{v=><small>{v}</small>}</For></>}</Show>
              <Show when={comparison()}>{v=><div class="banner">
                {v().same_behavior?"Same behavior":"Behavior changed"} · {v().same_events?"same events":"first difference at "+v().first}
                <Show when={!v().same_events}><pre>{pretty(v())}</pre></Show>
              </div>}</Show>
              <Show when={active()}>{r=><>
                <b data-testid="graph-result">{label(r().disposition)} · {r().checkpoint.steps} steps · {r().clock_ms} ms</b>
                <p>{r().next??formatValue(r().result)}</p>
                <code class="break">{r().checkpoint.prefix}</code>
                <details><summary>Branch coverage</summary>
                  <For each={Object.entries(r().covered)}>{([name,count])=><div class="line pair"><code>{name}</code><span>{number(count)} visits</span></div>}</For>
                </details>
                <details open><summary>Execution log</summary>
                  <div class="graph-log"><For each={r().events}>{v=><button onClick={()=>choosePath(v.path)}><code>{v.index+1} · {v.path}</code><small>{v.actor} · {v.port} · {v.ms} ms</small></button>}</For></div>
                </details>
              </>}</Show>
            </div>
          </div>
          <div class="stack">
            <Show when={hasNode()}><NodeEditor node={node()} point={positions()[selected()]!} flow={flow()} doc={doc()} id={selected()} address={address()}
              save={edit} patch={patch} remove={remove} rename={rename} move={pos=>place(selected(),pos)}/></Show>
            <Panel title="Flow and clipboard">
              <label>Workflow ID<input value={word(doc().id)} maxLength={64} onChange={e=>edit({...doc(),id:e.currentTarget.value})}/></label>
              <label>Entry node<select value={word(flow().entry)} onChange={e=>setFlow({...flow(),entry:e.currentTarget.value})}><For each={Object.keys(nodes())}>{v=><option>{v}</option>}</For></select></label>
              <label class="check"><input type="checkbox" checked={clipboard().includes(selected())}
                onChange={e=>copy(ids=>e.currentTarget.checked?[...ids,selected()]:ids.filter(v=>v!==selected()))}/>Include selected node in copy</label>
              <button disabled={!clipboard().length} onClick={()=>void run("duplicate")}>Paste copy ({clipboard().length})</button>
              <div class="entry"><input value={newFlow()} aria-label="New flow ID" onInput={e=>setFlowID(e.currentTarget.value)} placeholder="New flow ID"/>
                <button onClick={addFlow}>Add flow</button></div>
              <div class="formgrid">
                <label>Step budget<input type="number" min="1" value={num(obj(doc().budget).steps)} onChange={e=>edit({...doc(),budget:{...obj(doc().budget),steps:e.currentTarget.valueAsNumber}})}/></label>
                <label>Time budget in ms<input type="number" min="1" value={num(obj(doc().budget).ms)} onChange={e=>edit({...doc(),budget:{...obj(doc().budget),ms:e.currentTarget.valueAsNumber}})}/></label>
              </div>
            </Panel>
            <Variables flow={flow()} setFlow={setFlow} primary={current()==="main"} doc={doc()} save={edit}/>
          </div>
        </div>
      </>}>
        <Panel title="Graph document"><textarea class="code-input" aria-label="Workflow source" rows="26" spellcheck={false} value={source()} onInput={e=>type(e.currentTarget.value)}/>
          <button onClick={()=>void apply(source())}>Validate and apply</button></Panel>
      </Show>
    </Show>
  </div>
}
