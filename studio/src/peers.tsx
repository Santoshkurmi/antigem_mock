import {createSignal, For, onMount, Show} from "solid-js"
import {errorText,every} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {Dict} from "./service-types"
import type {ClientProps,EditorProps} from "./protocols"

export function Editor(p:EditorProps) {
  const config=()=>p.service.config!
  const update=(fields:Dict)=>p.change({...config(),...fields})
  function framing(mode:string) {
    update({framing:mode,transport:mode==="datagram"?"udp":"tcp",delimiter:mode==="delimiter"?10:undefined,
      size:mode==="fixed"?3:undefined,lose_every:undefined,reverse_pairs:undefined})
  }
  return <Panel title="Byte protocol" tools={<span class="tag">Loopback only</span>}>
    <div class="two">
      <label>Framing<select value={String(config().framing)} onChange={e=>framing(e.currentTarget.value)}>
        <option value="prefix">TCP · 16-bit length</option><option value="fixed">TCP · Fixed bytes</option>
        <option value="delimiter">TCP · Delimiter</option><option value="datagram">UDP · Datagram</option>
      </select></label>
      <label>Byte order<select value={String(config().endian)} onChange={e=>update({endian:e.currentTarget.value})}>
        <option value="big">Big endian</option><option value="little">Little endian</option>
      </select></label>
      <Show when={config().framing==="fixed"}><label>Frame bytes<input type="number" min="1" max="1024" value={Number(config().size)} onChange={e=>update({size:e.currentTarget.valueAsNumber})}/></label></Show>
      <Show when={config().framing==="delimiter"}><label>Delimiter byte<input type="number" min="0" max="255" value={Number(config().delimiter)} onChange={e=>update({delimiter:e.currentTarget.valueAsNumber})}/></label></Show>
      <label>Connection limit<input type="number" min="1" max="16" value={Number(config().capacity)} onChange={e=>update({capacity:e.currentTarget.valueAsNumber})}/></label>
      <label>Idle timeout (ms)<input type="number" min="100" max="30000" value={Number(config().idle_ms)} onChange={e=>update({idle_ms:e.currentTarget.valueAsNumber})}/></label>
      <Show when={config().transport==="udp"}>
        <label>Drop every Nth packet (0 disables)<input type="number" min="0" value={Number(config().lose_every??0)} onChange={e=>update({lose_every:e.currentTarget.valueAsNumber})}/></label>
        <label><input type="checkbox" checked={!!config().reverse_pairs} onChange={e=>update({reverse_pairs:e.currentTarget.checked})}/> Reverse pairs</label>
      </Show>
      <label>Device reply<select value={String(config().response)} onChange={e=>update({response:e.currentTarget.value,reply_hex:e.currentTarget.value==="literal"?"002A43":undefined})}>
        <option value="echo">Echo</option><option value="upper">Uppercase ASCII</option>
        <option value="sequence">Peer counter (4 bytes)</option><option value="literal">Fixed reply</option>
      </select></label>
      <Show when={config().response==="literal"}><label>Reply hex<input value={String(config().reply_hex)} onChange={e=>update({reply_hex:e.currentTarget.value})}/></label></Show>
    </div>
    <label>Field layout<textarea rows="5" value={pretty(config().fields??[])} onChange={e=>{
      try{const fields=JSON.parse(e.currentTarget.value);if(!Array.isArray(fields))throw Error();update({fields})}
      catch{p.issue("Enter an array of fields with name, offset, size and kind.")}
    }}/></label>
    <small>Each field uses a byte offset and size. Choose u16, u32, utf8 or hex.</small>
    <p>Activate your changes, then start each listener in the client.</p>
    <button onClick={p.open}>Open device client</button>
  </Panel>
}
type Listener={service:string;port:number;pending:number;active:number;capacity:number;events:{ms:number;event:string;port:number;bytes:number}[]}
type Answer={passed:boolean;sent_ms:number[];packets:{hex:string;ms:number;fields:Dict;passed:boolean}[]}
const sample=pretty([{at_ms:0,hex:"002a43",expect_fields:{reading:42,unit:"C"}}])
export default function PeerClient(p:ClientProps){
  const profiles=()=>p.project.active?.services.filter(v=>v.kind==="peer")??[]
  const [service,setService]=createSignal(profiles()[0]!.id)
  const [list,setList]=createSignal<Listener[]>([])
  const current=()=>list().find(l=>l.service===service())
  const [script,setScript]=createSignal(service()==="meter"?sample:pretty([{at_ms:0,text:"hello"}]))
  const [result,setResult]=createSignal<Answer>()
  const [busy,setBusy]=createSignal(false),[issue,setIssue]=createSignal("")
  const [port,setPort]=createSignal(0),[key,setKey]=createSignal(1)
  const [ticket,setTicket]=createSignal("")
  const call=<T,>(action:string,body:Dict={})=>p.api.post<T>("service-peers",{action:"peer_"+action,...(action==="status"?{}:{expected:p.project.revision,service:service()}),...body})
  let version=0
  async function refresh(){
    const seq=++version
    try{const status=await call<{listeners:Listener[]}>("status")
      if(seq===version){setList(status.listeners);if(!current())setTicket("")}
    }catch(e){if(seq===version)setIssue(errorText(e))}
  }
  onMount(()=>void refresh())
  every(1000,()=>{if(!busy())void refresh()})
  async function run(action:string){
    setIssue("");setBusy(true);setTicket("");setResult(undefined)
    try{
      if(action==="client")setResult(await call<Answer>(action,{packets:JSON.parse(script())}))
      else if(action==="permit"){
        const grant=await call<{ticket:string}>(action,{source_port:port()})
        setTicket(grant.ticket)
        setTimeout(()=>{if(ticket()===grant.ticket)setTicket("")},10000)
      }else await call(action,action==="start"?{key_id:key()}:{})
      await refresh()
    }catch(e){setIssue(e instanceof SyntaxError?"Enter a JSON array of packets.":errorText(e))}
    finally{setBusy(false)}
  }
  return <div class="two">
    <div class="stack">
      <Panel title="Device client" tools={<span class="tag">{current()?"Listening":"Stopped"}</span>}>
        <label>Device service<select disabled={busy()} value={service()} onChange={e=>{
          setService(e.currentTarget.value);setResult(undefined);setTicket("");setIssue("")
          setScript(service()==="meter"?sample:pretty([{at_ms:0,text:"hello"}]))
        }}><For each={profiles()}>{v=><option value={v.id}>{v.id} · {String(v.config!.transport).toUpperCase()}</option>}</For></select></label>
        <Show when={current()} fallback={<>
          <label>Service key ID<input type="number" min="1" value={key()} onInput={e=>setKey(e.currentTarget.valueAsNumber)}/></label>
          <button class="primary" disabled={busy()} onClick={()=>void run("start")}>Start listener</button>
        </>}>{l=><>
          <code class="svc-command">127.0.0.1:{l().port}</code>
          <p>{l().active} of {l().capacity} peers connected · {l().pending} reserved</p>
          <button disabled={busy()} onClick={()=>void run("stop")}>Stop listener</button>
          <details><summary>Connect another local client</summary>
            <label>Bound source port<input type="number" min="1024" max="65535" onInput={e=>setPort(e.currentTarget.valueAsNumber)}/></label>
            <button disabled={busy()||!port()} onClick={()=>void run("permit")}>Issue ticket</button>
            <Show when={ticket()}><p>Use within 10 seconds. Send these 48 ASCII bytes before TCP frames or with each UDP datagram.</p><code class="svc-command">{ticket()}</code></Show>
          </details>
        </>}</Show>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
      <Panel title="Packet playback">
        <label>Packets<textarea rows="9" value={script()} onInput={e=>setScript(e.currentTarget.value)}/></label>
        <small>Set at_ms and one of text, hex or generate. Check replies with expect_hex or expect_fields.</small>
        <div class="actions"><button onClick={()=>setScript(pretty([{at_ms:0,generate:3},{at_ms:100,generate:4}]))}>Generate pair</button>
        <button class="primary" disabled={!current()||busy()} onClick={()=>void run("client")}>Play and check</button></div>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="Reply bytes"><Show when={result()} fallback={<p>Play a packet to inspect its bytes and decoded fields.</p>}>{answer=><>
        <strong>{answer().passed?"Packet checks passed":"Packet checks failed"}</strong>
        <For each={answer().packets}>{(packet,i)=><section>
          <p>Sent at {answer().sent_ms[i()]} ms · Read at {packet.ms} ms · {packet.passed?"Passed":"Failed"}</p>
          <code class="svc-command">{packet.hex||"Empty packet"}</code><pre>{pretty(packet.fields)}</pre>
        </section>}</For>
      </>}</Show></Panel>
      <Panel title="Listener activity">
        <For each={current()?.events.slice(-16).reverse()} fallback={<p>No activity yet.</p>}>{e=>
          <p>{e.ms} ms · Port {e.port} · {e.event} · {e.bytes} bytes</p>}</For>
      </Panel>
    </div>
  </div>
}
