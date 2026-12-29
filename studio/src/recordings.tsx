import {For,Show,batch,createResource,createSignal} from "solid-js"
import {download,errorText,every,label,number} from "./api"
import {Panel,Context} from "./sections"
import {pretty,Doc} from "./doc"
import {Icon} from "./icons"

type Status={active:boolean;remaining_ms:number|null;turns:number;rejected:number;quarantine:{reason:string;bytes:number}[]}
type Preview={recording:Doc;removed:string[];unresolved:string[];exportable:boolean}
type Info={id:string;turns:number;artifacts:number;checksum:string;attribution:string;missing:string[];read_only:boolean}
type Receipt={pass:boolean;failures:string[];cases:{id:string;status:number;rule:string;bytes:number;pass:boolean}[];digest:string}
type Pack={data:Doc;info:Info}
type Delta={match:boolean;first?:{index?:number;field:string}}
const postBody=(key:"source"|"pack",text:string)=>'{"action":"'+(key==="source"?"review":"inspect")+'","'+key+'":'+text+'}'

export default function Recordings(p:Context){
  const [status,{refetch}]=createResource(()=>p.api.read<Status>("packs"))
  const [preview,review]=createSignal<Preview>()
  const [text,edit]=createSignal<string>()
  const [confirmed,confirm]=createSignal(false)
  const [pack,load]=createSignal<Pack>()
  const [base,pin]=createSignal<Pack>()
  const [strict,mode]=createSignal(false)
  const [receipt,report]=createSignal<Receipt>()
  const [step,seek]=createSignal(1)
  const [busy,setBusy]=createSignal(false)
  const [message,say]=createSignal("")
  const [error,warn]=createSignal("")
  const command=<T,>(action:string,data:object={})=>p.api.post<T>("packs",{action,...data})
  every(2500,()=>{void refetch()})
  async function perform(job:()=>Promise<void>){
    if(busy())return
    setBusy(true);warn("");say("")
    try{await job()}catch(e){warn(errorText(e))}
    finally{setBusy(false);void refetch()}
  }
  function show(v:Preview){
    batch(()=>{review(v);edit(pretty(v.recording));confirm(false)})
    say(v.exportable?"Check all retained text before sealing.":"Replace each [REVIEW] marker, then check the draft again.")
  }
  async function setPack(data:Doc,info?:Info){
    const checked=info??await command<Info>("inspect",{pack:data})
    batch(()=>{load({data,info:checked});seek(1);report(undefined);confirm(false)})
    say(checked.read_only?"Some dependencies are missing. Inspection only.":"Pack verified. No active rule changed.")
  }
  async function open(file:File){
    if(file.size>1024000){warn("Choose a JSON file smaller than 1,024,000 bytes.");return}
    const raw=new TextDecoder("utf-8",{fatal:true}).decode(await file.arrayBuffer())
    let input:Doc
    try{input=JSON.parse(raw)}catch{
      // Send a fixed invalid command to quarantine malformed input without reflecting it.
      await command("invalid")
      return
    }
    if(typeof input?.schema==="string"&&input.schema.startsWith("antigem.pack/")){
      await setPack(input,await p.api.post<Info>("packs",postBody("pack",raw)))
    }else show(await p.api.post<Preview>("packs",postBody("source",raw)))
  }
  function reset(){
    batch(()=>{review(undefined);edit(undefined);confirm(false);load(undefined);pin(undefined);report(undefined);warn("");say("")})
  }
  return <div class="stack">
    <div class="two">
      <Panel title="Synthetic capture" tools={<span class="badge">{status()?.active?"Recording":"Off"}</span>}>
        <p>Use invented data only. Mark requests with <code>x-mock-synthetic: true</code>. The server discards samples when the window closes.</p>
        <div class="pair"><b>{number(status()?.turns)} / 64 turns</b><small>{number(status()?.rejected)} skipped {status()?.active?" · "+Math.ceil((status()?.remaining_ms??0)/1000)+" s left":""}</small></div>
        <div class="cluster">
          <button disabled={busy()} onClick={()=>void perform(async()=>{
            if(status()?.active){await command("clear");reset();say("Capture stopped and local samples cleared.")}
            else{await command("start",{seconds:300});say("Capture enabled for five minutes.")}
          })}>{status()?.active?"Stop and clear":"Capture for 5 minutes"}</button>
          <button disabled={busy()||!status()?.turns} onClick={()=>void perform(async()=>show(await command<Preview>("captured")))}>Review captured turns</button>
        </div>
      </Panel>
      <Panel title="Open a recording or pack" tools={<button disabled={busy()} onClick={reset}>Clear desk</button>}>
        <p>Open local JSON for review. Only the local simulator receives the file. Importing never applies rules or starts tools.</p>
        <label>Recording or pack<input type="file" accept=".json,application/json" disabled={busy()} onChange={e=>{
          const f=e.currentTarget.files?.[0];e.currentTarget.value=""
          if(f)void perform(()=>open(f))
        }}/></label>
        <div class="cluster"><button disabled={busy()} onClick={()=>void perform(async()=>show(await command<Preview>("review",{source:await command("example")})))}>
          <Icon name="project"/>Load example</button>
          <Show when={status()?.quarantine.length}><button disabled={busy()} onClick={()=>void perform(async()=>{await command("dismiss")})}>Dismiss rejections</button></Show></div>
        <Show when={status()?.quarantine.length}><details><summary>{status()?.quarantine.length} quarantined requests</summary>
          <For each={status()?.quarantine.slice().reverse()}>{v=><p>{label(v.reason)} · {number(v.bytes)} bytes</p>}</For></details></Show>
      </Panel>
    </div>
    <Show when={message()}><small role="status">{message()}</small></Show>
    <Show when={error()}><p class="warning" role="alert">{error()}. The selected pack is unchanged.</p></Show>
    <div class="two">
      <Show when={text()!==undefined} fallback={<Panel title="Redaction preview"><p>Choose a recording to see filtered fields and edit a local copy. The copy disappears when you leave this page.</p></Panel>}>
        <Panel title="Redaction preview" tools={<button disabled={busy()} onClick={()=>void perform(async()=>{
          try{JSON.parse(text()??"")}catch{warn("Fix the draft JSON to review it");return}
          show(await p.api.post<Preview>("packs",postBody("source",text()??"")))
        })}>Check draft</button>}>
          <Show when={preview()} fallback={<small>Draft changed. Run the check before sealing.</small>}>{v=><>
            <div class="pair"><b>{v().removed.length} fields filtered</b><span class="badge" classList={{bad:!v().exportable}}>{v().unresolved.length} unresolved</span></div>
            <Show when={v().removed.length+v().unresolved.length}><details open={!v().exportable}><summary>Field paths</summary>
              <For each={v().unresolved}>{x=><p class="warning">Replace <code>{x}</code></p>}</For>
              <For each={v().removed.slice(0,32)}>{x=><p>Filtered <code>{x}</code></p>}</For>
              <Show when={v().removed.length>32}><small>Showing the first 32 filtered paths.</small></Show></details></Show>
          </>}</Show>
          <label>Sanitized recording<textarea class="code-input" rows={12} spellcheck={false} value={text()} disabled={busy()}
            onInput={e=>{edit(e.currentTarget.value);confirm(false);review(undefined);say("")}}/></label>
          <label class="check"><input type="checkbox" disabled={!preview()?.exportable||busy()} checked={confirmed()} onChange={e=>confirm(e.currentTarget.checked)}/>I reviewed all retained text and have permission to share it</label>
          <button class="primary" disabled={!confirmed()||!preview()?.exportable||busy()} onClick={()=>void perform(async()=>{
            await setPack(await command<Doc>("seal",{source:preview()?.recording,reviewed:true}))
          })}>Seal reviewed pack</button>
        </Panel>
      </Show>
      <Show when={pack()} fallback={<Panel title="Offline replay"><p>Seal a reviewed recording or open a pack to run expectations, download the extracted rules and compare replies.</p></Panel>}>{v=>
        <Panel title={v().info.id} tools={<span class="badge">{v().info.read_only?"Inspection only":"Verified"}</span>}>
          <p class="break">{v().info.attribution} · {v().info.turns} {v().info.turns===1?"turn":"turns"} · {v().info.artifacts} {v().info.artifacts===1?"file":"files"}</p>
          <details><summary>Manifest checksum</summary><code class="break">{v().info.checksum}</code></details>
          <Show when={!v().info.read_only} fallback={<p class="warning">Missing {v().info.missing.join(", ")}</p>}>
            <div class="cluster">
              <button class="primary" disabled={busy()} onClick={()=>void perform(async()=>{report(await command<Receipt>("run",{pack:v().data}))})}><Icon name="play"/>Run offline</button>
              <button disabled={busy()} onClick={()=>download("reviewed.pack.json",v().data)}>Download pack</button>
              <button disabled={busy()} onClick={()=>void perform(async()=>download("extracted.rules.json",await command("rules",{pack:v().data})))}>Extract rules</button>
            </div>
            <Show when={receipt()}>{result=><div class="run">
              <b>{result().pass?"All expectations passed":result().failures.length+" failed"} · zero effects</b>
              <div class="choices"><For each={result().cases}>{row=><div class="pair line">
                <span>{label(row.id)} · {row.status} · {row.bytes} B</span>
                <Show when={!row.pass} fallback={<span class="badge">Pass</span>}>
                  <button disabled={busy()} onClick={()=>void perform(async()=>setPack(await command<Doc>("minimize",{pack:v().data,target:row.id})))}>Minimize {row.id}</button>
                </Show>
              </div>}</For></div>
              <details><summary>Replay digest</summary><code class="break">{result().digest}</code></details>
            </div>}</Show>
            <div class="cluster"><label>Through turn<input class="narrow" type="number" min={1} max={v().info.turns} value={step()} onInput={e=>seek(e.currentTarget.valueAsNumber)}/></label>
              <button disabled={busy()} onClick={()=>void perform(async()=>show(await command<Preview>("review",{source:await command("branch",{pack:v().data,through:step()})})))}>Branch into draft</button></div>
            <div class="cluster"><button disabled={busy()} onClick={()=>{pin(v());say("Baseline pinned. Open or seal another pack to compare.")}}>Pin baseline</button>
              <Show when={base()}><button disabled={busy()} onClick={()=>void perform(async()=>{
                const result=await command<Delta>("compare",{pack:v().data,other:base()?.data,strict:strict()})
                const index=result.first?.index
                say(result.match?"Replies match.":"First difference · "+(index===undefined?"":"turn "+(index+1)+" · ")+result.first?.field)
              })}>Compare replies</button></Show></div>
            <Show when={base()}><label class="check"><input type="checkbox" checked={strict()} onChange={e=>mode(e.currentTarget.checked)}/>Compare timing and text segments too</label></Show>
          </Show>
        </Panel>
      }</Show>
    </div>
  </div>
}
