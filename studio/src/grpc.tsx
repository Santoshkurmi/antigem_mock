import {createSignal,For,onMount,Show} from "solid-js"
import {errorText} from "./api"
import {Panel} from "./sections"
import {pretty} from "./doc"
import type {ClientProps,EditorProps} from "./protocols"
import type {Dict} from "./service-types"

type Field={name:string;number:number;type:string;presence:boolean;list:boolean;map:boolean;enum:string[]|null;oneof:string|null}
type Profile={service:string;contract:{type:string;source:string;sha256:string;fields:Field[];methods:Record<string,[boolean,boolean]>}
  listener:{port:number;active:number;finished:number;cancelled:number}|null}
type Response={passed:boolean;replies:Dict[];status:number;received:number;tag:string}

export function Editor(p:EditorProps){
  const cfg=()=>p.service.config!
  async function load(file?:File){
    if(!file)return
    if(!file.size||file.size>4096){p.issue("Choose a local descriptor of 1 to 4096 bytes.");return}
    try{
      p.change({...cfg(),descriptor:Array.from(new Uint8Array(await file.arrayBuffer()))})
      p.issue("")
    }catch{p.issue("The descriptor could not be read.")}
  }
  return <Panel title="Protocol Buffers" tools={<span class="tag">Station · h2c</span>}>
    <p>Use the reviewed demo.v1.Station descriptor set. Review rejects schema changes, reflection and compressed messages. The application reads only the binary descriptor.</p>
    <label>Local descriptor set<input type="file" accept=".pb,.bin,.protoset" onChange={e=>void load(e.currentTarget.files?.[0])}/></label>
    <small>{Array.isArray(cfg().descriptor)?(cfg().descriptor as number[]).length:0} bytes · Identity encoding · Loopback only</small>
    <label>Watch interval in ms<input type="number" min="1" max="250" value={Number(cfg().interval_ms)} onChange={e=>p.change({...cfg(),interval_ms:e.currentTarget.valueAsNumber})}/></label>
    <p>Activate the project first. Open the client to inspect the contract and start a listener with your service key.</p>
    <button onClick={p.open}>Open gRPC client</button>
  </Panel>
}

const a={sequence:0,sensor:"wind",readings:[-1,4],labels:{site:"hill"},mode:"ACTIVE",note:"north"}
const b={sequence:1,sensor:"wind",readings:[5],payload:"YQ=="}
const shapes=["Unary","Server streaming","Client streaming","Bidirectional"]
function shape(pair:[boolean,boolean]){return shapes[Number(pair[0])*2+Number(pair[1])]}

export default function RpcClient(p:ClientProps){
  const [profiles,list]=createSignal<Profile[]>([])
  const [service,choose]=createSignal(p.project.active?.services.find(v=>v.kind==="grpc")?.id??"")
  const current=()=>profiles().find(v=>v.service===service())
  const [key,setKey]=createSignal(1),[tag,setTag]=createSignal("hill")
  const [method,select]=createSignal("Echo")
  const [steps,send]=createSignal(pretty([{at_ms:0,message:a}]))
  const [expected,expect]=createSignal(pretty([a]))
  const [deadline,setDeadline]=createSignal(2000),[copies,setCopies]=createSignal(3)
  const [fail,setFail]=createSignal(false),[result,show]=createSignal<Response>()
  const [busy,lock]=createSignal(false),[issue,warn]=createSignal("")
  function example(name:string){
    select(name);show();setFail(false);setCopies(3);warn("")
    const data=(name==="Chat"||name==="Collect")?[a,b]:[a]
    send(pretty(data.map((message,i)=>({at_ms:i*100,message}))))
    expect(pretty(name==="Collect"?[b]:name==="Watch"?[a,a,a]:data))
  }
  async function action(op:string){
    lock(true);warn("")
    try{
      const scope={action:"grpc_"+op,service:service(),expected:p.project.revision}
      if(op==="play"){
        show()
        const call={method:method(),steps:JSON.parse(steps()),expect:JSON.parse(expected()),tag:tag(),
          deadline_ms:deadline(),copies:method()==="Watch"?copies():1,fail:fail()}
        show(await p.api.post<Response>("service-grpc",{...scope,call}))
      }else if(op!=="status"){
        show()
        await p.api.post("service-grpc",op==="start"?{...scope,key_id:key()}:scope)
      }
      const data=await p.api.post<{profiles:Profile[]}>("service-grpc",{action:"grpc_status"})
      list(data.profiles)
    }catch(e){warn(e instanceof SyntaxError?"Check both JSON arrays.":errorText(e))}
    finally{lock(false)}
  }
  onMount(()=>void action("status"))
  return <div class="two">
    <div class="stack">
      <Panel title="Native gRPC client" tools={<button disabled={busy()} onClick={()=>void action("status")}>Refresh RPCs</button>}>
        <fieldset class="svc-unset" disabled={busy()}>
          <div class="two">
            <label>RPC service<select onChange={e=>{choose(e.currentTarget.value);example("Echo")}}><For each={profiles()}>{v=><option>{v.service}</option>}</For></select></label>
            <label>Service key ID<input type="number" min="1" value={key()} disabled={!!current()?.listener} onInput={e=>setKey(e.currentTarget.valueAsNumber)}/></label>
          </div>
          <Show when={current()?.listener} fallback={<button class="primary" onClick={()=>void action("start")}>Start gRPC listener</button>}>{v=><>
            <code class="svc-command">127.0.0.1:{v().port} · {v().active} active · {v().finished} finished · {v().cancelled} cancelled</code>
            <button onClick={()=>void action("stop")}>Stop gRPC listener</button>
          </>}</Show>
          <label>RPC method<select value={method()} onChange={e=>example(e.currentTarget.value)}>
            <For each={Object.entries(current()?.contract.methods??{})}>{([name,pair])=><option value={name} selected={name===method()}>{name} · {shape(pair)}</option>}</For>
          </select></label>
          <div class="two">
            <label>Station metadata<input value={tag()} onInput={e=>{show();setTag(e.currentTarget.value)}}/></label>
            <label>Deadline in ms<input type="number" min="1" max="5000" value={deadline()} onInput={e=>{show();setDeadline(e.currentTarget.valueAsNumber)}}/></label>
          </div>
          <Show when={method()==="Watch"}><label>Reply count<input type="number" min="1" max="8" value={copies()} onInput={e=>{show();setCopies(e.currentTarget.valueAsNumber)}}/></label></Show>
          <label>Timed messages<textarea rows="10" value={steps()} onInput={e=>{show();send(e.currentTarget.value)}}/></label>
          <label>Expected replies<textarea rows="7" value={expected()} onInput={e=>{show();expect(e.currentTarget.value)}}/></label>
          <label><input type="checkbox" checked={fail()} onChange={e=>{show();setFail(e.currentTarget.checked)}}/> End with UNAVAILABLE and expect status 14</label>
          <div class="cluster">
            <button class="primary" disabled={!current()?.listener} onClick={()=>void action("play")}>Run RPC</button>
            <button onClick={()=>example(method())}>Restore sample</button>
          </div>
        </fieldset>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="Replies and trailers">
        <Show when={result()} fallback={<p>Run the selected method to compare decoded messages and final status.</p>}>{r=><>
          <strong role="status">{r().passed?"Typed replies matched":"RPC check failed"}</strong>
          <p>grpc-status {r().status} · x-received {r().received} · x-station {r().tag}</p>
          <pre>{pretty(r().replies)}</pre>
        </>}</Show>
      </Panel>
      <Panel title="Descriptor explorer">
        <Show when={current()?.contract}>{c=><>
          <b>{c().type}</b>
          <For each={c().fields}>{f=>
            <code class="svc-command">{f.number} · {f.name} · {f.map?"map":f.type.slice(5).toLowerCase()}{f.list?" list":""}{f.oneof?" · oneof "+f.oneof:f.presence?" · presence":""} {f.enum?.join(" / ")}</code>
          }</For>
          <details><summary>View station.proto and digest</summary><pre>{c().source}</pre><code class="svc-command">{c().sha256}</code></details>
        </>}</Show>
      </Panel>
    </div>
  </div>
}
