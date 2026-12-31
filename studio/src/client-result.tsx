import {For,Show,Switch,Match,createSignal,createMemo} from "solid-js"
import {Icon} from "./icons"
import {pretty} from "./doc"
import {number,label} from "./api"

export type Transfer={id:number;state:string;status?:number;method:string;available?:boolean;kept?:boolean;bytes?:number;elapsed_us?:number;
  chunks?:number;frame_sizes?:number[];redacted?:boolean;progress?:{bytes:number;chunks:number};timing_us?:{connect:number;headers:number;first_data:number};
  headers?:[string,string][];cookies?:string[];base64?:string
}
export type Book={running:number[];entries:Transfer[];peer?:number;local:string;websocket:boolean}
export type Channel={state:string;id:number;code?:number;acked:number;protocol:string;resumable:boolean;paused:boolean;total:number;
  messages:{id:number;direction:string;bytes:number;at_us:number;text?:string;base64?:string;redacted?:boolean}[]}
export type Comparison={same_body:boolean;same_status:boolean;same_headers:boolean;bytes:number[];first_byte?:number}
export const ms=(us?:number)=>us===undefined?"—":(us/1000).toFixed(2)+" ms"
function content(row:Transfer,format:string){
  if(row.base64===undefined)return row.redacted?"This response contained private fields and was withheld.":"Body unavailable. Enable Keep response before sending to view it again."
  if(format==="Base64")return row.base64
  if(!row.base64)return "Empty body"
  const bytes=Uint8Array.from(atob(row.base64),ch=>ch.charCodeAt(0))
  let raw:string
  try{raw=new TextDecoder("utf-8",{fatal:true}).decode(bytes)}
  catch{return "Binary response · "+number(bytes.length)+" bytes. Select Base64 to inspect the original bytes."}
  if(format==="Raw")return raw
  try{return pretty(JSON.parse(raw))}catch{
    return row.headers?.some(([k,v])=>k==="content-type"&&v.includes("json"))?"Malformed JSON · showing raw data\n\n"+raw:raw
  }
}
export function Response(p:{row:Transfer}){
  const [tab,open]=createSignal("Formatted")
  const rendered=createMemo(()=>content(p.row,tab()))
  return <>
    <div class="cluster client-stats" role="status">
      <b class="badge" classList={{"svc-bad":(p.row.status??500)>=400||p.row.state!=="complete"}}>{p.row.status?"HTTP "+p.row.status:label(p.row.state)}</b>
      <small><Icon name="clock"/>{ms(p.row.elapsed_us)}</small><small><Icon name="box"/>{number(p.row.bytes??p.row.progress?.bytes)} B</small>
      <small><Icon name="stream"/>{p.row.chunks??p.row.progress?.chunks??0} {(p.row.chunks??p.row.progress?.chunks)===1?"chunk":"chunks"}</small>
    </div>
    <Show when={p.row.state!=="complete"}>
      <p class="warning">{label(p.row.state)}. Check the server receipt before retrying a write.</p>
    </Show>
    <div class="svc-nav"><For each={["Formatted","Raw","Base64","Headers","Timing"]}>{name=>
      <button aria-pressed={tab()===name} onClick={()=>open(name)}>{name}</button>}</For></div>
    <Switch>
      <Match when={tab()==="Headers"}>
        <For each={p.row.headers}>{([name,value])=><div class="client-kv"><b>{name}</b><code>{value}</code></div>}</For>
        <b>Set cookies</b><code>{p.row.cookies?.join(", ")||"None"}</code>
        <small>Cookie values and unreviewed response headers stay masked.</small>
      </Match>
      <Match when={tab()==="Timing"}>
        <Show when={p.row.timing_us} fallback={<p>No complete timing sample.</p>}>{t=><>
          <For each={[["Connection",t().connect],["Response headers",t().headers],["First bytes",t().first_data],["Total",p.row.elapsed_us??0]] as [string,number][]}>
            {([name,value])=><div class="client-time"><div class="pair"><small>{name}</small><code>{ms(value)}</code></div><progress value={value} max={p.row.elapsed_us||1}/></div>}
          </For>
          <small>Elapsed time from the start. First 64 body chunk sizes in bytes</small><code>{p.row.frame_sizes?.join(" · ")||"No body"}</code>
        </>}</Show>
      </Match>
      <Match when={true}><pre class="client-body" aria-label="Response data">{rendered()}</pre></Match>
    </Switch>
  </>
}
export function Console(p:{row:Channel;act:(op:string,args?:Record<string,unknown>)=>void;notice:string}){
  const [text,enter]=createSignal("hello")
  const [format,as]=createSignal("Text")
  const [filter,find]=createSignal("")
  const [direction,select]=createSignal("")
  const [expected,expect]=createSignal("welcome")
  const [mode,check]=createSignal("contains")
  const frames=()=>p.row.messages.filter(m=>(!direction()||m.direction===direction())&&
    (!filter()||(m.text??m.base64??"").includes(filter()))).toReversed()
  return <>
    <div class="pair"><b class="badge" classList={{"svc-bad":p.row.state!=="open"}}>{label(p.row.state)} {p.row.code}</b><small>{p.row.protocol} · {p.row.total??0} {p.row.total===1?"message":"messages"} · ack {p.row.acked??0}</small></div>
    <Show when={p.row.state==="open"}>
      <div class="cluster">
        <select class="narrow" aria-label="Message type" value={format()} onChange={e=>as(e.currentTarget.value)}><option>Text</option><option>Base64</option></select>
        <button class="bare" onClick={()=>p.act("pause",{paused:!p.row.paused})}><Icon name={p.row.paused?"play":"pause"}/>{p.row.paused?"Resume incoming":"Pause incoming"}</button>
      </div>
      <textarea aria-label="Outgoing message" class="code-input" rows={2} value={text()} onInput={e=>enter(e.currentTarget.value)}/>
      <div class="pair"><button class="bare" onClick={()=>{as("Text");enter('{"op":"subscribe","room":"orders"}')}}>Use subscription</button>
        <button class="primary" onClick={()=>p.act("send",{[format()==="Text"?"text":"base64"]:text()})}>Send message <Icon name="arrow"/></button>
      </div>
    </Show>
    <div class="cluster svc-base">
      <input class="stretch" aria-label="Filter messages" placeholder="Filter messages…" value={filter()} onInput={e=>find(e.currentTarget.value)}/>
      <select class="narrow" aria-label="Direction" onChange={e=>select(e.currentTarget.value)}><option value="">Both ways</option><option value="in">Received</option><option value="out">Sent</option></select>
    </div>
    <div class="client-feed">
      <For each={frames()} fallback={<small>No matching messages</small>}>{m=><div class="client-frame">
        <small><b class="svc-method" data-verb={m.direction==="in"?"GET":"POST"}>{m.direction==="in"?"↓ In":"↑ Out"}</b> #{m.id} · {ms(m.at_us)} · {m.bytes} B</small>
        <code>{m.redacted?"[redacted]":m.text??"Base64 · "+m.base64}</code>
      </div>}</For>
    </div>
    <div class="cluster">
      <select class="narrow" aria-label="Assertion" onChange={e=>check(e.currentTarget.value)}><option value="contains">Contains</option><option value="equals">JSON equals</option><option value="base64">Base64 equals</option></select>
      <input class="stretch" aria-label="Expected message" value={expected()} onInput={e=>expect(e.currentTarget.value)}/>
      <button onClick={()=>p.act("assert",{[mode()]:expected()})}>Check received</button>
    </div>
    <Show when={p.notice}><p role="status" class={p.notice.startsWith("Passed")?"svc-notice":"warning"}>{p.notice}</p></Show>
  </>
}
