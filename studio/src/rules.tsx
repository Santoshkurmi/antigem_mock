import {For,Index,Show,createMemo,createSignal} from "solid-js"
import {AuthorContext,Doc,Json,list,num,obj,word,withItem,without,pretty} from "./doc"
import {Condition,FieldList,RawNode} from "./conditions"
import {Panel} from "./sections"
import {Icon} from "./icons"

const defaultActions=()=>[{text:"Hello from the mock."},{finish:"stop"}] as Json[]
const defaultMatch=()=>({field:"last_user.text",eq:"Hello"})

function Reply(p:{actions:Json[];change:(a:Json[])=>void;source:()=>void;library:Doc}){
  const swap=(i:number,v:Json)=>p.change(withItem(p.actions,i,v))
  return <div class="stack tight">
    <Index each={p.actions}>{(raw,i)=>{
      const step=()=>obj(raw())
      const templ=()=>obj(step().template)
      return <Show when={typeof step().text==="string"||typeof templ().$text==="string"} fallback={
        <Show when={typeof step().finish==="string"} fallback={<RawNode value={raw()} open={p.source}/>}>
          <label>Finish<select value={word(step().finish)} onChange={e=>swap(i,{finish:e.currentTarget.value})}>
            <For each={["stop","length","failed","interrupted"]}>{x=><option>{x}</option>}</For>
          </select></label>
        </Show>}>
        <label>{step().text!==undefined?"Reply text":"Text template"}<textarea rows="3"
          value={word(step().text,word(templ().$text))} onInput={e=>swap(i,step().text!==undefined?{text:e.currentTarget.value}:{template:{$text:e.currentTarget.value}})}/></label>
        <Show when={p.actions.length===2}>
          <div class="cluster">
            <button onClick={()=>swap(i,step().text!==undefined?{template:{$text:word(step().text)}}:{text:word(templ().$text)})}>
              {step().text!==undefined?"Use template":"Use literal"}</button>
            <Show when={Object.keys(p.library).length}>
              <select class="narrow" aria-label="Use snippet" onChange={e=>{
                if(e.currentTarget.value)swap(i,{template:{$call:e.currentTarget.value}})
              }}><option value="">Use snippet</option><For each={Object.keys(p.library)}>{n=><option>{n}</option>}</For></select>
            </Show>
          </div>
        </Show>
      </Show>
    }}</Index>
  </div>
}

function Actions(p:{rule:Doc;change:(r:Doc)=>void;parent:AuthorContext}){
  const variants=()=>list(p.rule.sequence)
  const choice=()=>obj(p.rule.selection)
  const weights=()=>list(choice().weights).map(v=>num(v))
  const labels=()=>list(choice().labels)
  const total=()=>weights().reduce((a,b)=>a+b,0)
  const snippets=()=>obj(obj(p.parent.document.templates).snippets)
  const reveal=()=>p.parent.go("JSON")
  const samples=()=>p.parent.evaluation?.decision.winner===p.rule.id?p.parent.evaluation?.distribution:undefined
  return <div class="stack">
    <Show when={variants().length} fallback={<>
      <Reply actions={list(p.rule.actions)} change={actions=>p.change({...p.rule,actions})} source={reveal} library={snippets()}/>
      <Show when={Array.isArray(p.rule.actions)}>
        <button onClick={()=>p.change({...without(p.rule,"actions","exhaustion"),sequence:[p.rule.actions!,defaultActions()],
          selection:{mode:"weighted",labels:["regular","alternate"],weights:[7,3]}})}>Add weighted alternative</button>
      </Show>
    </>}>
      <Show when={choice().mode==="weighted"} fallback={<RawNode value={variants()} open={reveal}/>}>
        <div class="distribution" aria-label="Weighted distribution">
          <For each={weights()}>{weight=><span style={{"flex-grow":weight}}/>}</For>
        </div>
        <Index each={variants()}>{(v,i)=><div class="run stack tight">
          <div class="formgrid">
            <label>Outcome {i+1}<input value={word(labels()[i])} onInput={e=>p.change({...p.rule,selection:{...choice(),labels:withItem(labels(),i,e.currentTarget.value)}})}/></label>
            <label>Weight {i+1}<input type="number" min="0" value={weights()[i]} onInput={e=>p.change({...p.rule,selection:{...choice(),weights:withItem(weights(),i,e.currentTarget.valueAsNumber)}})}/></label>
          </div>
          <div class="pair"><small>{total()>0?((weights()[i]??0)*100/total()).toFixed(1)+"%":"Invalid total"}</small>
            <Show when={samples()}>{s=><b>{s().counts[i]} / {s().draws} draws</b>}</Show></div>
          <Reply actions={list(v())} source={reveal} library={snippets()} change={actions=>p.change({...p.rule,sequence:withItem(variants(),i,actions)})}/>
          <button class="bare" disabled={variants().length<=1} onClick={()=>{
            const remove=(_:unknown,j:number)=>j!==i
            p.change({...p.rule,sequence:variants().filter(remove),selection:{...choice(),labels:labels().filter(remove),weights:weights().filter(remove)}})
          }}>Remove outcome</button>
        </div>}</Index>
        <button onClick={()=>p.change({...p.rule,sequence:[...variants(),defaultActions()],selection:{
          ...choice(),labels:[...labels(),"option-"+(variants().length+1)],weights:[...weights(),1]}})}>Add outcome</button>
        <button onClick={()=>void p.parent.evaluate()}>Sample distribution</button>
      </Show>
    </Show>
    <Show when={p.rule.wire}><details><summary>Native settings</summary><RawNode value={p.rule.wire!} open={reveal}/></details></Show>
  </div>
}
function Library(p:AuthorContext){
  const templates=()=>obj(p.document.templates)
  const snippets=()=>obj(templates().snippets)
  const [name,setName]=createSignal("")
  const [text,setText]=createSignal("")
  const add=()=>{
    p.edit({...p.document,templates:{...templates(),snippets:{...snippets(),[name()]:{$text:text()}}}})
    setName("");setText("")
  }
  return <Panel title="Reusable snippets">
    <For each={Object.entries(snippets())}>{([key,v])=><details><summary>{key}</summary><pre>{pretty(v)}</pre></details>}</For>
    <label>Snippet name<input value={name()} placeholder="greeting" onInput={e=>setName(e.currentTarget.value)}/></label>
    <label>Snippet text<textarea value={text()} placeholder={"Hello, ${capture.name}"} onInput={e=>setText(e.currentTarget.value)}/></label>
    <button disabled={!/^[A-Za-z0-9_-]{1,64}$/.test(name())||name() in snippets()} onClick={add}>Save snippet</button>
  </Panel>
}
export default function Rules(p:AuthorContext){
  const rows=()=>list(p.document.rules).map(v=>obj(v))
  const rule=createMemo(()=>rows()[p.index])
  const order=createMemo(()=>rows().map((r,i)=>({r,i})).sort((a,b)=>num(b.r.priority)-num(a.r.priority)))
  const active=()=>rule()??{}
  const save=(r:Doc)=>p.edit({...p.document,rules:withItem(rows(),p.index,r)})
  const patch=(fields:Doc)=>save({...active(),...fields})
  const append=()=>{
    let n=rows().length+1
    while(rows().some(r=>r.id==="reply-"+n))n++
    p.edit({...p.document,rules:[...rows(),{id:"reply-"+n,priority:10,when:defaultMatch(),actions:defaultActions()}]})
    p.select(rows().length-1)
  }
  const states=()=>Object.keys(obj(obj(p.document.session).states))
  const probe=async(path:string)=>{await p.evaluate(path)}
  return <div class="split">
    <FieldList/>
    <div class="stack">
      <Panel title="Priority order" tools={<button onClick={append}><Icon name="plus"/>Add rule</button>}>
        <div class="choices">
          <For each={order()}>{({r,i})=><button class="choice" aria-pressed={p.index===i} onClick={()=>p.select(i)}>
            <span class="mark">{r.catch_all?"*":num(r.priority)}</span>
            <span><b>{word(r.id,"Unnamed")}</b><small>{r.catch_all?"Fallback":r.state?"In "+r.state:word(obj(r.when).field,"Condition group")}</small></span>
            <Icon name={r.id===p.evaluation?.decision.winner?"check":"right"}/>
          </button>}</For>
        </div>
        <small>A higher number wins. Fallback responds only on a miss. Identical conditions may shadow a lower rule.</small>
      </Panel>
      <Library {...p}/>
    </div>
    <div class="stack">
      <Show when={rule()} fallback={<Panel title="Rules"><p>Add a rule or open the source view.</p></Panel>}>
        <Panel title="Match a request" tools={<button onClick={()=>void p.evaluate()}>Test match</button>}>
          <div class="formgrid">
            <label>Rule ID<input value={word(active().id)} onInput={e=>patch({id:e.currentTarget.value})}/></label>
            <label>Priority<input type="number" value={num(active().priority)} onInput={e=>patch({priority:e.currentTarget.valueAsNumber})}/></label>
          </div>
          <Show when={states().length}>
            <label>State guard<select value={word(active().state)} onChange={e=>e.currentTarget.value?patch({state:e.currentTarget.value}):save(without(active(),"state"))}>
              <option value="">Any state</option><For each={states()}>{v=><option>{v}</option>}</For>
            </select></label>
          </Show>
          <label class="check"><input type="checkbox" checked={active().catch_all===true} onChange={e=>{
            if(e.currentTarget.checked)p.edit({...p.document,on_miss:"demo",rules:withItem(rows(),p.index,{...without(active(),"when"),catch_all:true})})
            else save({...without(active(),"catch_all"),when:defaultMatch()})
          }}/>Use this response as the fallback</label>
          <Show when={!active().catch_all}><Condition value={obj(active().when)} change={v=>patch({when:v})} probe={probe}/></Show>
          <Show when={p.evaluation?.sample}>{v=><div class="probe"><small>{v().count} selected</small><pre>{pretty(v().values)}</pre></div>}</Show>
        </Panel>
        <Panel title="Reply">
          <Actions rule={active()} change={save} parent={p}/>
          <div class="cluster"><button class="destructive" disabled={rows().length===1} onClick={()=>{
            const rules=rows().filter((_,n)=>n!==p.index);p.edit({...p.document,rules});p.select(0)
          }}>Remove rule</button><button class="bare" onClick={()=>p.go("JSON")}>Edit in JSON <Icon name="arrow"/></button></div>
        </Panel>
      </Show>
    </div>
  </div>
}
