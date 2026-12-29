import {For,Index,Show,createEffect,createMemo,createResource,createSignal,onCleanup} from "solid-js"
import {Api,download,errorText,every,label,number} from "./api"
import {Panel,Context} from "./sections"
import {Icon} from "./icons"
import {Empty} from "./requests"
import "./manual.css"

type Settings={mode:"automatic"|"manual"|"hybrid";route?:string;account?:string;wait_ms:number;lease_ms:number}
type Job={id:number;version:number;operator?:string;model:string;key_id:number;route:string;stream:boolean;remaining_ms:number;lease_ms?:number;cursor:number;frames?:number;playing:boolean;started:boolean;offered_tools:number}
type State={settings:Settings;revision:number;queue:Job[];recordings:number[];history:{id:number;operator:string;disposition:string;sent:number;elapsed_ms:number;route:string}[]}
type Tool={name:string;fields:Record<string,string>}
type Preview={job:Job;token?:string;context?:{summary:{message_count:number};model:string;text?:string;tools:Tool[];suggestion?:{winner:string;plan:unknown}};preview?:string[];editable?:boolean;status?:number;mime?:string}
type Saved={rule?:{rules:Record<string,unknown>[]};timeline:unknown;disposition:string;status:number}
const seconds=(ms?:number)=>Math.ceil((ms??0)/1000)+"s"

function Configure(p:{api:Api;current:State;reload:()=>void}){
  const [config,set]=createSignal(p.current.settings)
  const [version,current]=createSignal(p.current.revision)
  const [notice,tell]=createSignal("")
  const [busy,writing]=createSignal(false)
  const patch=(value:Partial<Settings>)=>{set(c=>({...c,...value}));tell("")}
  const publish=async()=>{
    writing(true)
    try{
      const result=await p.api.post<State>("manual",{action:"configure",expected:version(),settings:config()})
      set(result.settings);current(result.revision)
      tell("Routing updated for new requests.")
      p.reload()
    }catch(e){tell(errorText(e))}
    finally{writing(false)}
  }
  return <div class="box inset stack tight">
    <div class="pair rail">
      <div><b>Route incoming requests</b><p>Active · {p.current.settings.mode} {p.current.settings.route??"on all routes"}</p></div>
      <div class="chips"><For each={["automatic","manual","hybrid"] as const}>{mode=>
        <button aria-pressed={config().mode===mode} onClick={()=>patch({mode})}>{mode[0]!.toUpperCase()+mode.slice(1)}</button>
      }</For></div>
      <button class="primary" disabled={busy()} onClick={()=>void publish()}>Apply routing</button>
    </div>
    <Show when={config().mode!=="automatic"}>
      <div class="formgrid settingsgrid">
        <label>Route<select value={config().route??""} onChange={e=>patch({route:e.currentTarget.value||undefined})}>
          <option value="">All generation routes</option><For each={["chat","responses","messages","generate_content","interactions"]}>{k=><option value={k}>{label(k)}</option>}</For>
        </select></label>
        <label>Account label<input value={config().account??""} placeholder="Any label" onInput={e=>patch({account:e.currentTarget.value||undefined})}/></label>
        <label>Maximum wait in ms<input type="number" min="100" max="55000" value={config().wait_ms} onInput={e=>patch({wait_ms:e.currentTarget.valueAsNumber})}/></label>
        <label>Claim lease in ms<input type="number" min="100" max="55000" value={config().lease_ms} onInput={e=>patch({lease_ms:e.currentTarget.valueAsNumber})}/></label>
      </div>
      <small>{config().mode==="manual"?"Hold each eligible generation.":"Answer matching rules automatically and hold misses."} An unanswered request times out. A route change leaves already queued requests in place.</small>
    </Show>
    <Show when={notice()}><small role="status">{notice()}</small></Show>
    <Show when={p.current.revision>version()}><div class="banner pair">Another operator changed routing.
      <button onClick={()=>{set(p.current.settings);current(p.current.revision);tell("")}}>Reload routing</button>
    </div></Show>
  </div>
}

function Recording(p:{api:Api;id:number;reload:()=>void;close:()=>void}){
  const [entry]=createResource(()=>p.id,id=>p.api.post<Saved>("manual",{action:"recording",id}))
  const [ruleID,setID]=createSignal("operator")
  const [match,setMatch]=createSignal("")
  const [approved,approve]=createSignal(false)
  const rule=createMemo(()=>{
    if(entry.error||!entry()?.rule)return
    const source=JSON.parse(JSON.stringify(entry()!.rule))
    const r=source.rules[0]
    r.id=ruleID()
    if(match())r.when={all:[r.when,{field:"last_user.text",contains:match()}]}
    return source
  })
  async function remove(){
    await p.api.post("manual",{action:"forget",id:p.id})
    p.reload();p.close()
  }
  return <Panel title={"Review recording #"+p.id} tools={<button onClick={p.close}>Close</button>}>
    <Show when={entry()}>{r=><>
      <small>HTTP {r().status} · {label(r().disposition)}. Review every frame and remove private input before sharing.</small>
      <details open><summary>Recorded application bytes</summary><pre>{JSON.stringify(r().timeline,null,2)}</pre></details>
      <Show when={rule()} fallback={<small>This recording preserves exact bytes only. Edited native frames cannot safely become a portable rule.</small>}>
        <div class="formgrid">
          <label>Rule name<input maxLength="64" value={ruleID()} onInput={e=>{setID(e.currentTarget.value);approve(false)}}/></label>
          <label>Optional message contains<input value={match()} onInput={e=>{setMatch(e.currentTarget.value);approve(false)}}/></label>
        </div>
        <details><summary>Parameterized rule</summary><pre>{JSON.stringify(rule(),null,2)}</pre></details>
      </Show>
      <label class="check"><input type="checkbox" checked={approved()} onChange={e=>approve(e.currentTarget.checked)}/>I reviewed this synthetic output for sensitive values.</label>
      <div class="cluster">
        <button disabled={!approved()} onClick={()=>download("manual-"+p.id+".json",r().timeline)}>Export timeline</button>
        <Show when={rule()}><button disabled={!approved()||!/^[A-Za-z0-9_-]{1,64}$/.test(ruleID())} onClick={()=>download("reviewed-rule.json",rule())}>Export rule</button></Show>
        <button class="destructive" onClick={()=>void remove()}>Forget recording</button>
      </div>
    </>}</Show>
  </Panel>
}
function textFor(frame:string){
  try{
    const parsed=JSON.parse(frame.split("\n").find(v=>v.startsWith("data: "))!.slice(6))
    const text=parsed.choices?.[0]?.delta?.content??parsed.delta?.text
    return typeof text==="string"?text:undefined
  }catch{return}
}

function Compose(p:{api:Api;initial:Preview;status?:Job;operator:string;done:()=>void;refresh:()=>void}){
  const [last,set]=createSignal(p.initial)
  const [chunks,parts]=createSignal([""])
  const [kind,format]=createSignal("Text")
  const [thinking,think]=createSignal("")
  const [usage,inputTokens]=createSignal(0)
  const [sent,outputTokens]=createSignal(0)
  const [pace,speed]=createSignal(100)
  const [interrupt,cut]=createSignal(0)
  const [status,http]=createSignal(429)
  const [calls,propose]=createSignal<{name:string;args:string}[]>([])
  const [native,extra]=createSignal("{}")
  const [record,keep]=createSignal(false)
  const [preview,frames]=createSignal<string[]>()
  const [editable,enable]=createSignal(false)
  const [issue,warn]=createSignal("")
  const [busy,waiting]=createSignal(false)
  const [edit,select]=createSignal(-1)
  const [text,rewrite]=createSignal("")
  const context=p.initial.context!
  const job=()=>p.status&&p.status.version>=last().job.version?p.status:last().job
  let secret=p.initial.token
  onCleanup(()=>{secret=undefined})
  function dirty(){frames(undefined);warn("")}
  const active=()=>job().started
  const authorized=()=>!!p.status&&p.status.operator===p.operator
  async function act(action:string,params:Record<string,unknown>={}){
    if(!secret||busy())return
    waiting(true);warn("")
    try{
      const v=await p.api.post<Preview>("manual",{action,expected:last().job.version,operator:p.operator,token:secret,id:job().id,...params})
      secret=v.token
      set(v)
      if(v.preview){frames(v.preview);select(-1)}
      if(v.editable!==undefined)enable(v.editable)
      if(!secret)p.done()
      p.refresh()
    }catch(e){warn(errorText(e))}
    finally{waiting(false)}
  }
  function stage(){
    try{
      const draft={parts:kind()==="Text"?chunks():[],json:kind()==="JSON"?JSON.parse(chunks()[0]!):undefined,
        thinking:thinking()||undefined,usage:[usage(),sent()],calls:calls().map(c=>({name:c.name,arguments:JSON.parse(c.args)})),
        native:JSON.parse(native()),pace_ms:pace(),record:record(),interrupt_after:interrupt()||undefined,
        error_status:kind()==="Error"?status():undefined}
      void act("preview",{draft})
    }catch{warn("Check the JSON body, native fields and function arguments.")}
  }
  return <Panel title={"Reply to #"+p.initial.job.id} tools={<span class="badge pending">Lease {seconds(job().lease_ms)}</span>}>
    <div class="pair"><strong>{job().model} · {job().stream?"Stream":"JSON"}</strong>
      <small>Key #{job().key_id} · {context.summary.message_count} {context.summary.message_count===1?"message":"messages"}</small>
    </div>
    <Show when={context.text}><pre>{context.text}</pre></Show>
    <Show when={issue()}><div class="warning" role="alert">{issue()}</div></Show>
    <Show when={!authorized()}>
      <div class="banner pair">This claim ended. Nothing else can be sent.<button onClick={p.done}>Close composer</button></div>
    </Show>
    <fieldset disabled={busy()||!authorized()} class="stack formbody">
      <div class="cluster">
        <button onClick={()=>void act("hold")}><Icon name="clock"/>Extend lease</button>
        <Show when={!active()}>
          <button onClick={()=>void act("release")}>Release</button>
          <button class="destructive" onClick={()=>void act("decline")}>Decline</button>
        </Show>
      </div>
      <Show when={!active()}>
        <Show when={context.suggestion}>{r=><details class="line">
          <summary>Automatic suggestion · {r().winner}</summary><pre>{JSON.stringify(r().plan,null,2)}</pre>
          <button onClick={()=>void act("accept")}>Accept suggestion</button>
        </details>}</Show>
        <div class="chips modebar"><For each={["Text","JSON","Error"]}>{v=><button aria-pressed={v===kind()} onClick={()=>{format(v);dirty()}}>{v}</button>}</For></div>
        <Show when={kind()!=="Error"} fallback={<label>HTTP error<input type="number" min="400" max="599" value={status()} onInput={e=>{http(e.currentTarget.valueAsNumber);dirty()}}/></label>}>
          <Index each={kind()==="JSON"?chunks().slice(0,1):chunks()}>{(value,i)=>
            <label>{kind()==="JSON"?"JSON content":"Text chunk "+(i+1)}
              <textarea rows={3} value={value()} placeholder="Write a synthetic reply…" onInput={e=>{
                const next=chunks().slice();next[i]=e.currentTarget.value;parts(next);dirty()
              }}/>
            </label>
          }</Index>
          <Show when={kind()==="Text"}><div class="cluster">
            <button onClick={()=>{parts([...chunks(),""]);dirty()}}><Icon name="plus"/>Add chunk</button>
            <Show when={chunks().length>1}><button onClick={()=>{parts(chunks().slice(0,-1));dirty()}}>Remove last</button></Show>
          </div></Show>
          <Show when={job().route!=="chat"}>
            <label>Synthetic thinking summary<textarea value={thinking()} onInput={e=>{think(e.currentTarget.value);dirty()}}/></label>
          </Show>
          <Show when={context.tools.length}>
            <div class="stack tight"><h3>Offered functions</h3>
              <For each={context.tools}>{tool=><div class="pair">
                <div><b>{tool.name}</b><p><code>{JSON.stringify(tool.fields)}</code></p></div>
                <button onClick={()=>{propose([...calls(),{name:tool.name,args:"{}"}]);dirty()}}>Add call</button>
              </div>}</For>
              <Index each={calls()}>{(c,i)=><div class="stack tight">
                <label>Arguments · {c().name}<textarea value={c().args} onInput={e=>{
                  const list=calls().slice();list[i]={name:c().name,args:e.currentTarget.value};propose(list);dirty()
                }}/></label>
                <button onClick={()=>{propose(calls().filter((_,n)=>n!==i));dirty()}}>Remove call</button>
              </div>}</Index>
            </div>
          </Show>
          <details><summary>Usage, timing and native fields</summary>
            <div class="formgrid">
              <label>Input units<input type="number" min="0" value={usage()} onInput={e=>{inputTokens(e.currentTarget.valueAsNumber);dirty()}}/></label>
              <label>Output units<input type="number" min="0" value={sent()} onInput={e=>{outputTokens(e.currentTarget.valueAsNumber);dirty()}}/></label>
              <label>Event interval in ms<input type="number" value={pace()} onInput={e=>{speed(e.currentTarget.valueAsNumber);dirty()}}/></label>
              <label>Interrupt after (0 disables)<input type="number" min="0" value={interrupt()} onInput={e=>{cut(e.currentTarget.valueAsNumber);dirty()}}/></label>
            </div>
            <label>Additional native fields<textarea value={native()} onInput={e=>{extra(e.currentTarget.value);dirty()}}/></label>
          </details>
        </Show>
        <label class="check"><input type="checkbox" checked={record()} onChange={e=>{keep(e.currentTarget.checked);dirty()}}/>Keep synthetic output for review and replay</label>
        <button onClick={stage}>Preview exact events</button>
      </Show>
      <Show when={preview()}>{records=><>
        <div class="pair"><strong>Application frames</strong><small>{job().cursor} of {records().length} sent</small></div>
        <div class="playback cluster">
          <button class="primary" disabled={job().playing} onClick={()=>void act("play")}><Icon name="play"/>Play</button>
          <button disabled={job().playing} onClick={()=>void act("step")}>Send one event</button>
          <button disabled={!job().playing} onClick={()=>void act("pause")}>Pause stream</button>
          <Show when={active()}><button class="destructive" onClick={()=>void act("end")}>End early</button></Show>
        </div>
        <div class="tape"><For each={records()}>{(frame,n)=>
          <div class="line" classList={{sent:n()<job().cursor}}>
            <div class="pair"><small>#{n()+1} · {n()<job().cursor?"Sent":"Queued"}</small>
              <Show when={editable()&&n()>=job().cursor&&!job().playing&&textFor(frame)!==undefined}>
                <button class="bare" onClick={()=>{rewrite(textFor(frame)!);select(n())}}>Edit event {n()+1}</button>
              </Show>
            </div>
            <Show when={n()===edit()} fallback={<pre>{frame}</pre>}>
              <label>Unsent text<textarea value={text()} onInput={e=>rewrite(e.currentTarget.value)}/></label>
              <button onClick={()=>void act("patch",{index:n(),text:text()})}>Apply unsent edit</button>
            </Show>
          </div>
        }</For></div>
      </>}</Show>
    </fieldset>
  </Panel>
}

export function Manual(p:Context){
  const operator="operator-"+crypto.randomUUID().slice(0,8)
  const [state,{refetch}]=createResource(()=>p.api.read<State>("manual"))
  const [mine,claim]=createSignal<Preview>()
  const [review,inspect]=createSignal<number>()
  const [warning,warn]=createSignal("")
  const [pending,busy]=createSignal(false)
  const refresh=()=>{void refetch()}
  every(450,()=>{if(!state.loading)refresh()})
  const active=createMemo(()=>state()?.queue.find(j=>j.id===mine()?.job.id))
  async function take(job:Job){
    if(pending())return
    busy(true);warn("")
    try{
      const grant=await p.api.post<Preview>("manual",{action:"claim",expected:job.version,id:job.id,operator})
      claim(grant);inspect(undefined)
      refresh()
    }catch(e){warn(errorText(e))}
    finally{busy(false)}
  }
  const done=()=>{claim(undefined);refresh()}
  return <Show when={state()}>{s=><>
    <Configure api={p.api} current={s()} reload={refresh}/>
    <Show when={warning()}><div role="alert" class="warning">{warning()}</div></Show>
    <div class="split manual-page">
      <div class="stack">
        <Panel title={"Waiting · "+s().queue.length} tools={<small>{operator}</small>}>
          <For each={s().queue} fallback={<Empty title="Queue is empty" icon="sessions" body="Choose manual or hybrid routing, then send a request from your test client."/>}>{j=>
            <div class="run stack tight"><div class="pair"><b>#{j.id} · {j.model}</b><span class="badge pending">{seconds(j.remaining_ms)}</span></div>
              <small>{label(j.route)} · {j.stream?"Stream":"JSON"} · {number(j.offered_tools)} tools</small>
              <Show when={!j.operator} fallback={<span>{j.operator===operator?"Claimed here":"Claimed by another operator"} · {seconds(j.lease_ms)}</span>}>
                <button disabled={pending()||!!mine()} onClick={()=>void take(j)}>Claim #{j.id}</button>
              </Show>
            </div>
          }</For>
        </Panel>
        <Panel title="Recent decisions">
          <For each={s().history.toReversed().slice(0,20)} fallback={<small>No completed interventions.</small>}>{r=><div class="line">
            <div class="pair"><strong>#{r.id} · {label(r.disposition)}</strong><small>{r.sent} events</small></div>
            <small>{r.operator} · {number(r.elapsed_ms)} ms</small>
            <Show when={s().recordings.includes(r.id)}>
              <button class="bare" onClick={()=>inspect(r.id)}>Review recording #{r.id}</button>
            </Show>
          </div>}</For>
        </Panel>
      </div>
      <div class="stack">
        <Show when={review()} keyed>{id=><Recording api={p.api} id={id} close={()=>inspect(undefined)} reload={refresh}/>}</Show>
        <Show when={mine()} keyed fallback={<Show when={!review()}><div class="box">
          <Empty title="Claim a request to compose a reply" icon="edit" body="Only the current claim holder can send, edit or release a response."/>
        </div></Show>}>{grant=>
          <Compose api={p.api} initial={grant} status={active()} operator={operator} done={done} refresh={refresh}/>
        }</Show>
      </div>
    </div>
  </>}</Show>
}
