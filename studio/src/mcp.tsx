import {For,Show,createMemo,createResource,createSignal} from "solid-js"
import {Context,Copy,Panel} from "./sections"
import {errorText,every,number} from "./api"
import {pretty} from "./doc"
import {Icon} from "./icons"

type Policy={versions:string[];actors:string[];runs:string[];keys:number[];tools:string[];sampling:boolean;elicitation:boolean}
type View={revision:number;config:Policy;sessions:number;active:number;pending_input:number;requests:number;dropped:number;
  recent:{ordinal:number;version:string;method:string}[]}
type Draft={expected:number;text:string}
const saved="mcp-policy"

export default function MCP(p:Context){
  const [state,{refetch}]=createResource(()=>p.api.read<View>("mcp"))
  const [draft,update]=createSignal<Draft|undefined>(p.api.drafts.get(saved) as Draft|undefined)
  const [ready,check]=createSignal(false)
  const [notice,say]=createSignal("")
  const [error,warn]=createSignal("")
  const [busy,wait]=createSignal(false)
  const url=()=>p.workspace.service+"/mcp"
  const revision=()=>state()?.revision??0
  const active=()=>!!state()?.config.versions.length
  const valid=createMemo(()=>{
    try{
      const v:Policy=JSON.parse(draft()?.text??"")
      return v&&Array.isArray(v.versions)&&Array.isArray(v.actors)&&Array.isArray(v.tools)?v:undefined
    }catch{return undefined}
  })
  function edit(d?:Draft){
    update(d);check(false);warn("");say("")
    if(d)p.api.drafts.set(saved,d);else p.api.drafts.delete(saved)
  }
  async function work(fn:()=>Promise<void>){
    if(busy())return
    wait(true);warn("");say("")
    try{await fn()}catch(e){warn(errorText(e))}
    finally{wait(false);void refetch()}
  }
  async function install(d:Draft){
    await p.api.post("mcp",'{"action":"configure","expected":'+d.expected+',"config":'+d.text+'}')
    edit();say("Policy installed. Reconnect clients with the selected revision.")
  }
  every(1800,()=>void refetch())
  return <div class="stack">
    <div class="pair">
      <span class="badge">{active()?"Listening locally":"Disabled"}</span>
      <div class="cluster">
        <button disabled={busy()||!!draft()} onClick={()=>void work(async()=>{
          const expected=revision()
          edit({expected,text:pretty(await p.api.post("mcp",{action:"example"}))})
        })}>Load MCP example</button>
        <Show when={revision()}><button disabled={busy()||!!draft()} onClick={()=>edit({expected:revision(),text:pretty(state()?.config)})}>Edit policy</button></Show>
        <button onClick={()=>void refetch()}>Refresh peer</button>
      </div>
    </div>
    <Show when={error()}><p class="warning" role="alert">{error()}. Review the live policy before retrying.</p></Show>
    <Show when={notice()}><small role="status">{notice()}</small></Show>
    <Show when={draft()}>{d=><Panel title={"Review MCP policy · r"+d().expected}>
      <p>Use test key IDs only. A new policy disconnects existing sessions. The example allows the default test key and the developer and writer actors in the demo run.</p>
      <label>MCP policy JSON<textarea class="code-input" spellcheck={false} rows={13} value={d().text} disabled={busy()}
        onInput={e=>edit({expected:d().expected,text:e.currentTarget.value})}/></label>
      <Show when={!valid()}><small>Supply a policy object with versions, actors and tools.</small></Show>
      <Show when={valid()?.sampling||valid()?.elicitation}>
        <p class="warning">Client input is enabled. A real client might start a paid model call or prompt a person. Only connect synthetic stubs.</p>
        <label class="check"><input type="checkbox" checked={ready()} onChange={e=>check(e.currentTarget.checked)}/>Only isolated stub clients will connect</label>
      </Show>
      <Show when={d().expected!==revision()}><p class="warning">Another owner changed the policy. Your draft is preserved.</p></Show>
      <div class="cluster">
        <button class="primary" disabled={busy()||d().expected!==revision()||!valid()||!!(valid()?.sampling||valid()?.elicitation)&&!ready()}
          onClick={()=>void work(()=>install(d()))}>Apply MCP policy</button>
        <button disabled={busy()} onClick={()=>edit()}>Discard draft</button>
      </div>
    </Panel>}</Show>
    <div class="two">
      <div class="stack">
        <Panel title="Connect a test client">
          <div class="pair"><code class="break">{url()}</code><Copy text={url()}/></div>
          <p>Send a test bearer with MCP scope. Leave the provider unrestricted. Supply <code>x-mock-run</code> and <code>x-mock-actor</code> matching the policy.</p>
          <For each={state()?.config.versions} fallback={<p>No protocol revision is active.</p>}>{v=>
            <div class="pair line">
              <span><b>{v}</b> · {v==="2026-07-28"?"Stateless":"Session"}</span>
              <button disabled={busy()} onClick={()=>void work(async()=>{
                await p.api.post("mcp",{action:"disable",version:v,expected:revision()})
                say(v+" disabled. Provider endpoints remain available.")
              })}>Disable {v}</button>
            </div>}
          </For>
          <Show when={active()}><dl>
            <dt>Key IDs</dt><dd>{state()?.config.keys.join(", ")}</dd>
            <dt>Runs</dt><dd class="break">{state()?.config.runs.join(", ")}</dd>
            <dt>Actors</dt><dd class="break">{state()?.config.actors.join(", ")}</dd>
            <dt>Input permissions</dt><dd>{[state()?.config.sampling?"Sampling":"",state()?.config.elicitation?"Elicitation":""].filter(Boolean).join(", ")||"Off"}</dd>
          </dl></Show>
        </Panel>
        <Panel title="Available fixtures">
          <p>Install tools separately and create a virtual project using the same key and run. Approval requests appear in the registry.</p>
          <div class="cluster">
            <button onClick={()=>p.go("Tool registry")}><Icon name="tools"/>Tool registry</button>
            <button onClick={()=>p.go("Virtual files")}><Icon name="files"/>Virtual files</button>
          </div>
        </Panel>
      </div>
      <div class="stack">
        <Panel title="Traffic" tools={<span class="badge">{number(state()?.requests)} messages</span>}>
          <p>{number(state()?.sessions)} sessions · {number(state()?.active)} in flight · {number(state()?.pending_input)} awaiting input</p>
          <div class="choices"><For each={state()?.recent.toReversed()} fallback={<p>Waiting for an MCP client.</p>}>{item=>
            <div class="line pair"><code class="break">{item.method}</code><small>#{item.ordinal} · {item.version}</small></div>}
          </For></div>
          <small>Last 40 method labels. Arguments and tokens are excluded.</small>
        </Panel>
        <Panel title="Delivery faults">
          <p>Each action affects the next matching request across this peer. Dropped changes so far · {number(state()?.dropped)}</p>
          <div class="cluster"><For each={["drop_notification","partial_reply"]}>{action=>
            <button disabled={!active()||busy()} onClick={()=>void work(async()=>{
              await p.api.post("mcp",{action})
              say(action==="partial_reply"?"Next HTTP tool response will end early.":"Next change notification will be dropped.")
            })}>{action==="partial_reply"?"Cut next reply":"Drop next notification"}</button>}
          </For></div>
        </Panel>
      </div>
    </div>
  </div>
}
