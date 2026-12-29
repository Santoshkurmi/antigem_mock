import {For,Show,createMemo,createResource,createSignal} from "solid-js"
import {Context,Panel} from "./sections"
import {download,every,label,errorText,number} from "./api"
import {pretty} from "./doc"
import {Icon} from "./icons"

type Tool={name:string;owner:string;class:string;enabled:boolean;approval:boolean;revision:number}
type Target={scope:{key_id:number;run:string;actor:string};call_id:string}
type Call={target:Target;stage:string;binding:string;owner:string;tool:string;revision:number;provider_request?:number;turn:number;
  observation:string;verified:boolean;returned?:string;deadline_ms:number}
type Detail=Call&{arguments:unknown;events:{stage:string;at_ms:number;text?:string}[];receipt?:{content:unknown;ok:boolean;result_id:string}}
type View={tools:Tool[];calls:Call[];revision:number;offers:number;now_ms:number}
type Source={schema:string;revision:number;tools:unknown[]}
type Draft={expected:number;text:string}
const key="tool-inventory"

export default function Toolbox(p:Context){
  const [state,{refetch}]=createResource(()=>p.api.read<View>("toolbox"))
  const [draft,setDraft]=createSignal<Draft|undefined>(p.api.drafts.get(key) as Draft|undefined)
  const [selected,select]=createSignal<Call>()
  const [confirmed,confirm]=createSignal("")
  const [notice,say]=createSignal("")
  const [error,warn]=createSignal("")
  const [busy,wait]=createSignal(false)
  const [filter,type]=createSignal("all")
  const [page,flip]=createSignal(0)
  const [disable,arm]=createSignal("")
  const command=<T,>(action:string,payload:object={})=>p.api.post<T>("toolbox",{action,...payload})
  const [detail,{refetch:inspect}]=createResource(selected,v=>command<Detail>("inspect",{target:v.target}))
  const revision=()=>state()?.revision??0
  const target=()=>detail()?.binding===selected()?.binding?detail():undefined
  const calls=createMemo(()=>state()?.calls.filter(v=>filter()==="all"||v.stage===filter()).toReversed()??[])
  const refresh=()=>{void refetch();if(selected())void inspect()}
  every(2000,refresh)
  function edit(d?:Draft){
    if(d)p.api.drafts.set(key,d);else p.api.drafts.delete(key)
    setDraft(d)
  }
  async function work(job:()=>Promise<void>){
    if(busy())return
    wait(true);warn("");say("")
    try{await job()}catch(e){warn(errorText(e))}
    finally{wait(false);refresh()}
  }
  function open(example:boolean){
    void work(async()=>{
      const expected=revision()
      const source=await command<Source>(example?"example":"source")
      if(!example&&source.revision!==expected){warn("Inventory changed. Refresh and try again.");return}
      source.revision=expected+1
      edit({text:pretty(source),expected})
    })
  }
  async function install(d:Draft){
    try{JSON.parse(d.text)}catch{warn("Fix the inventory JSON before applying it.");return}
    await p.api.post("toolbox",'{"action":"install","expected":'+d.expected+',"inventory":'+d.text+'}')
    edit();say("Inventory installed. Clients must discover tools again.")
  }
  function resolve(v:Detail,action:string,allow?:boolean){
    void work(async()=>{
      const next=await command<Detail>(action,{target:v.target,binding:v.binding,allow})
      confirm("");select(next);say("Call is "+label(next.stage)+".")
    })
  }
  return <div class="stack">
    <div class="pair">
      <div><b>Inventory r{number(revision())}</b> · {number(state()?.offers)} open {state()?.offers===1?"offer":"offers"} · {number(state()?.calls.length)} {state()?.calls.length===1?"call":"calls"}</div>
      <div class="cluster">
        <button disabled={busy()||!!draft()} onClick={()=>open(true)}>Load sample tools</button>
        <button disabled={busy()||!!draft()||!revision()} onClick={()=>open(false)}><Icon name="edit"/>Edit inventory</button>
        <button onClick={refresh}>Refresh tools</button>
      </div>
    </div>
    <Show when={error()}><div class="warning" role="alert">{error()}. Refresh and check the latest decision.</div></Show>
    <Show when={notice()}><small role="status">{notice()}</small></Show>
    <Show when={draft()}>{d=><Panel title={"Review inventory r"+(d().expected+1)}>
      <p>Each template runs on synthetic data. Write tools require approval. Installing a revision expires all offers and stops active calls. Unresolved receipts stay available for review.</p>
      <label>Tool inventory JSON<textarea class="code-input" rows={12} spellcheck={false} value={d().text}
        disabled={busy()} onInput={e=>edit({...d(),text:e.currentTarget.value})}/></label>
      <Show when={revision()!==d().expected}><div class="warning">Another owner changed the inventory. Your draft is preserved.</div></Show>
      <div class="cluster">
        <button disabled={busy()||revision()!==d().expected} class="primary" onClick={()=>void work(()=>install(d()))}>Install inventory</button>
        <button disabled={busy()} onClick={()=>edit()}>Discard draft</button>
      </div>
    </Panel>}</Show>
    <div class="split">
      <div class="stack">
        <Panel title="Tool offers">
          <For each={state()?.tools} fallback={<p>Install an inventory to let a test client discover tools. No handlers are active yet.</p>}>{t=>
            <div class="line pair">
              <div><b class="break">{t.name}</b> <small>r{t.revision}</small>
                <div><small>{t.owner} · {t.class}{t.approval?" · ask first":""}</small></div></div>
              <Show when={t.enabled} fallback={<span class="badge">Disabled</span>}>
                <Show when={armId(t)===disable()} fallback={<button disabled={busy()} aria-label={"Disable "+t.name} onClick={()=>arm(armId(t))}>Disable</button>}>
                  <div class="cluster"><button disabled={busy()} onClick={()=>void work(async()=>{
                    await command("disable",{expected:revision(),name:t.name})
                    arm("");say("Handler disabled. Open offers expired.")
                  })}>Confirm disable</button><button onClick={()=>arm("")}>Keep</button></div>
                </Show>
              </Show>
            </div>}
          </For>
        </Panel>
      </div>
      <div class="stack">
        <Panel title="Execution requests" tools={<select class="narrow" aria-label="Call filter" value={filter()} onChange={e=>{type(e.currentTarget.value);flip(0)}}>
          <option value="all">All calls</option><option value="approval">Approval</option><option value="unknown">Unresolved</option>
          <option value="reported">Client report</option><option value="completed">Completed</option>
        </select>}>
          <div class="choices"><For each={calls().slice(page()*40,page()*40+40)} fallback={<p>Waiting for a client. A model can propose an operation. The owner alone can grant a write.</p>}>
            {c=><button class="choice" aria-label={"Inspect "+c.target.call_id} aria-pressed={selected()?.binding===c.binding} onClick={()=>{confirm("");say("");warn("");select(c)}}>
              <Icon name="tools"/><span><b>{c.tool}</b><small>{c.target.scope.run} · {c.target.scope.actor} · {c.target.call_id}</small></span>
              <span class="badge" classList={{bad:["unknown","denied","failed"].includes(c.stage)}}>{label(c.stage)}</span>
            </button>}
          </For></div>
          <Show when={calls().length>40||page()}><div class="cluster">
            <button disabled={!page()} onClick={()=>flip(page()-1)}>Previous calls</button>
            <small>Page {page()+1}</small>
            <button disabled={(page()+1)*40>=calls().length} onClick={()=>flip(page()+1)}>More calls</button>
          </div></Show>
        </Panel>
        <Show when={target()}>{v=><Panel title={v().tool+" · r"+v().revision}>
          <div class="pair"><b>Key #{v().target.scope.key_id} · {v().target.scope.actor}</b><span class="badge">{label(v().stage)}</span></div>
          <small class="break">{v().target.scope.run} · {v().target.call_id} · Turn {v().turn}{v().provider_request?" · Request #"+v().provider_request:""} · {v().owner}</small>
          <label>Exact arguments<textarea class="code-input" readOnly rows={4} value={pretty(v().arguments)}/></label>
          <Show when={v().stage==="approval"}>
            <p>Allowing this request grants one synthetic proposal. A client-owned tool can still act outside this service. Keep that client isolated.</p>
            <label class="check"><input type="checkbox" checked={confirmed()===v().binding} onChange={e=>confirm(e.currentTarget.checked?v().binding:"")}/>I checked the actor and arguments</label>
            <div class="cluster"><button class="primary" disabled={busy()||confirmed()!==v().binding} onClick={()=>resolve(v(),"decide",true)}>Approve once</button>
              <button disabled={busy()} onClick={()=>resolve(v(),"decide",false)}>Deny request</button></div>
          </Show>
          <Show when={v().observation==="unknown"}><p class="warning">Execution is unverified. A success message alone cannot establish an effect.</p></Show>
          <Show when={v().stage==="unknown"}><button disabled={busy()} onClick={()=>resolve(v(),"reconcile")}>Reconcile receipt</button></Show>
          <Show when={v().receipt}>{r=><div class="run"><b>{r().ok?"Synthetic success":"Synthetic error"} · {r().result_id}</b>
            <pre>{pretty(r().content)}</pre><small>{v().returned?"Result returned":"Awaiting return"}</small></div>}</Show>
          <For each={v().events}>{e=><div class="pair line"><span class="break">{label(e.stage)}{e.text?" · "+e.text:""}</span><small>{number(e.at_ms)} ms</small></div>}</For>
          <button onClick={()=>download("tool-trace.json",v())}><Icon name="download"/>Download trace</button>
        </Panel>}</Show>
      </div>
    </div>
  </div>
  function armId(t:Tool){return revision()+"-"+t.name}
}
