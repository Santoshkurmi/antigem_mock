import {For,Show,createSignal,onMount} from "solid-js"
import {Context,Panel} from "./sections"
import {Failure,errorText,every,label} from "./api"

type Actor="coordinator"|"researcher"|"coder"|"reviewer"|"tester"
type Task={role:Actor;parent:Actor|null;generation:number;model:string;tools:string[];budget:number;spent:number;reserved:number
  status:string;snapshot:number;deadline:number;history:{generation:number;event:string;child?:Actor;child_generation?:number}[]}
type State={active:number;spent:number;reserved:number;artifacts:{constraints?:string;patch?:string}
  team:{tasks:Record<Actor,Task>;capacity:number;now:number;conflicts:number;accepted:[Actor,number][];checks:boolean[]
    checking:boolean;revision:number;source:string;effect:string;writes:number;approved:boolean;joined:boolean;canceled:number}}
type View={version:number;run:string;durable:boolean;unknown:number;state?:State;next?:{actor:Actor;command:{op:string}}}
const order:Actor[]=["coordinator","researcher","coder","reviewer","tester"]

export default function Team(p:Context){
  const [view,set]=createSignal<View>()
  const [busy,wait]=createSignal(false)
  const [problem,warn]=createSignal("")
  const [selected,select]=createSignal<Actor>("coordinator")
  const state=()=>view()?.state
  const task=()=>state()?.team.tasks[selected()]
  const running=()=>state()?.team.tasks.coordinator.status==="running"
  const unresolved=()=>["pending","unknown"].includes(state()?.team.effect??"")
  const next=()=>view()?.next
  async function refresh(){
    try{
      const v=await p.api.read<View>("team")
      if(v.version>=(view()?.version??0))set(v)
    }catch(e){warn(errorText(e))}
  }
  onMount(()=>void refresh())
  every(2500,()=>{if(!busy())void refresh()})
  async function apply(action:string,fields:object={},run=false){
    if(!view()||busy())return
    wait(true);warn("")
    try{
      let v=await p.api.post<View>("team",{action,expected:view()!.version,...fields})
      set(v)
      if(action==="start")select("coordinator")
      for(let i=0;run&&v.next&&i<32;i++){
        v=await p.api.post<View>("team",{action:"next",expected:v.version})
        set(v)
      }
    }catch(e){
      if(!(e instanceof Failure&&e.message==="team_reply_lost"))warn(errorText(e)+". Review the latest state before continuing.")
      await refresh()
    }finally{wait(false)}
  }
  function root(op:string){
    return apply("step",{step:{actor:"coordinator",generation:state()?.team.tasks.coordinator.generation,command:{op}}})
  }
  return <div class="stack">
    <Panel title="Repair team" tools={<button onClick={()=>void refresh()}>Refresh team</button>}>
      <p>Five actors repair a virtual file. The reviewer declines the first patch. A lost write reply requires a separate file check.</p>
      <Show when={view()}>{v=><>
        <div class="cluster">
          <span class="tag">{v().durable?"Private journal":"In memory"}</span>
          <small>{v().unknown} unknown Chat requests since startup</small>
        </div>
        <div class="cluster">
          <Show when={!running()&&!unresolved()}>
            <button class="primary" disabled={busy()} onClick={()=>void apply("start",{capacity:100,reverse:false})}>Start repair</button>
            <button disabled={busy()} onClick={()=>void apply("start",{capacity:100,reverse:true})}>Start coder first</button>
          </Show>
          <Show when={next()}>{n=><>
            <button class="primary" disabled={busy()} onClick={()=>void apply("next",{},true)}>Run to write</button>
            <button disabled={busy()} onClick={()=>void apply("next")}>Step · {n().actor} · {label(n().command.op)}</button>
          </>}</Show>
          <Show when={unresolved()}>
            <button disabled={busy()} onClick={()=>void root("probe")}>Verify virtual file</button>
          </Show>
          <Show when={running()}><button class="destructive" disabled={busy()} onClick={()=>void root("cancel")}>Cancel team</button></Show>
        </div>
      </>}</Show>
      <Show when={problem()}><p class="warning" role="alert">{problem()}</p></Show>
      <Show when={state()}>{s=><>
        <div class="cluster" role="status">
          <b>{view()?.run}</b><span>{s().active}/3 active children</span><span>{s().team.accepted.length}/4 results</span>
          <span>{s().spent} spent · {s().reserved} reserved · {s().team.capacity} total</span>
          <span>{s().team.canceled} canceled</span><span>{s().team.now} ms</span>
        </div>
        <Show when={s().team.effect==="unknown"}><p class="warning" role="alert">Write delivery unknown. Check the virtual file before starting another run.</p></Show>
        <Show when={s().team.effect==="verified"}><b role="status">Verified one virtual write at revision 3</b></Show>
      </>}</Show>
    </Panel>
    <Show when={state()}>{s=><div class="two">
      <Panel title="Task tree">
        <ul class="team-tree">
          <For each={order}>{role=>{
            const item=()=>s().team.tasks[role]
            return <li classList={{child:!!item().parent,grandchild:item().parent==="reviewer"}}>
              <button aria-pressed={selected()===role} onClick={()=>select(role)}>
                <b>{role}</b><span>{item().status}</span>
                <small>{item().parent??"root"} · generation {item().generation} · {item().spent}/{item().budget} units</small>
              </button>
            </li>
          }}</For>
        </ul>
      </Panel>
      <div class="stack">
        <Panel title={selected().charAt(0).toUpperCase()+selected().slice(1)+" history"}>
          <Show when={task()}>{t=><>
            <p>{t().model}{t().generation?" · snapshot "+t().snapshot+" · deadline "+t().deadline+" ms":""}</p>
            <div class="cluster"><For each={t().tools}>{name=><span class="tag">{label(name)}</span>}</For></div>
            <ol class="team-log"><For each={t().history} fallback={<li>Waiting for dispatch</li>}>{h=>
              <li><small>g{h.generation}</small> {label(h.event)}{h.child?" · "+h.child+" g"+h.child_generation:""}</li>}</For></ol>
          </>}</Show>
        </Panel>
        <Panel title="Shared artifacts">
          <b>src/sum.ts · revision {s().team.revision}</b><pre>{s().team.source}</pre>
          <p>{s().team.conflicts} stale proposal{s().team.conflicts===1?"":"s"} · {s().team.approved?"Approved":"Awaiting approval"} · {s().team.writes} virtual write{s().team.writes===1?"":"s"}</p>
          <Show when={s().artifacts.constraints}>{c=><p>Research · {c()}</p>}</Show>
          <Show when={s().artifacts.patch}>{patch=><details><summary>Proposed file</summary><pre>{patch()}</pre></details>}</Show>
          <p>Simulated checks · {s().team.checks.map(pass=>pass?"passed":"failed").join(" → ")||"waiting"}{s().team.checking?" · running":""}</p>
          <p>Return order · {s().team.accepted.map(([role,gen])=>role+" g"+gen).join(" → ")||"waiting"}</p>
        </Panel>
      </div>
    </div>}</Show>
  </div>
}
