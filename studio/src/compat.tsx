import {createSignal,For,onMount,Show} from "solid-js"
import type {ClientProps,EditorProps} from "./protocols"
import type {Dict} from "./service-types"
import {Panel} from "./sections"
import {pretty} from "./doc"
import {errorText} from "./api"

const modes:Record<string,string>={both:"HTTP/2 and HTTP/1.1",http1:"HTTP/1.1",http2:"HTTP/2"}
type Config={protocol:string;representation:string;extensions:string[];max_age:number}
type Listener={port:number;fingerprint:string;origin?:string;http1:number;http2:number;invalid_tls:number;transfers:number;cancelled:number}
type Profile={service:string;contract:Config&{paths:string[];methods:string[]};listener:Listener|null}
type Result={passed:boolean;status:number;bytes:number;headers:Record<string,string>;text:string|null;sets_cookie:boolean}

export function Editor(p:EditorProps){
  const cfg=()=>p.service.config as Config
  const update=(v:Partial<Config>)=>p.change({...cfg(),...v})
  return <Panel title="HTTPS response profile" tools={<span class="tag">TLS 1.3</span>}>
    <p>Review the method registry and the UTF-8 fixture before activation. Tunneling, reflection, method overrides, HTTP/3 and older TLS versions are unavailable.</p>
    <label>Negotiated protocols<select value={cfg().protocol} onChange={e=>update({protocol:e.currentTarget.value})}>
      <For each={Object.entries(modes)}>{([v,n])=><option value={v} selected={v===cfg().protocol}>{n}</option>}</For>
    </select></label>
    <label>Extension verbs<input value={cfg().extensions.join(", ")} onChange={e=>update({extensions:e.currentTarget.value.split(",").map(v=>v.trim()).filter(Boolean)})}/></label>
    <label>Response body<textarea rows="5" value={cfg().representation} onChange={e=>update({representation:e.currentTarget.value})}/></label>
    <label>Private cache seconds<input type="number" min="0" max="300" value={cfg().max_age} onChange={e=>update({max_age:e.currentTarget.valueAsNumber})}/></label>
    <p>Activate changes, then start the fixture from the client. Stop the listener to discard its certificate and key.</p>
    <button onClick={p.open}>Open HTTPS client</button>
  </Panel>
}

export default function Compat(p:ClientProps){
  const [profiles,list]=createSignal<Profile[]>([])
  const [service,pick]=createSignal(p.project.active?.services.find(v=>v.kind==="compat")?.id??"")
  const current=()=>profiles().find(v=>v.service===service())
  const [protocol,choose]=createSignal("http1")
  const [key,setKey]=createSignal(1),[origin,setOrigin]=createSignal("")
  const [method,setMethod]=createSignal("GET"),[path,setPath]=createSignal("/fixture")
  const [headers,setHeaders]=createSignal("{}"),[body,setBody]=createSignal("")
  const [status,expect]=createSignal(200),[result,show]=createSignal<Result>()
  const [busy,lock]=createSignal(false),[issue,warn]=createSignal("")
  const available=()=>Object.keys(modes).filter(k=>k!=="both"&&(current()?.contract.protocol==="both"||current()?.contract.protocol===k))
  function reset(){show();warn("")}
  function example(path:string,code:number,headers:Dict={}){
    reset();setMethod("GET");setBody("");setHeaders(pretty(headers));setPath(path);expect(code)
  }
  function select(id:string){
    pick(id);choose(available()[0]??"http1");example("/fixture",200)
  }
  async function run(op:string){
    lock(true);warn("")
    try{
      const scope={action:"compat_"+op,service:service(),expected:p.project.revision}
      if(op==="play"){
        show()
        const call={method:method(),protocol:protocol(),path:path(),headers:JSON.parse(headers()),body:body(),expect_status:status()}
        show(await p.api.post<Result>("service-compat",{...scope,call}))
      }else if(op!=="status"){
        show()
        await p.api.post("service-compat",op==="start"?{...scope,key_id:key(),origin_port:origin()?Number(origin()):undefined}:scope)
      }
      const data=await p.api.post<{profiles:Profile[]}>("service-compat",{action:"compat_status"})
      list(data.profiles)
      if(!available().includes(protocol()))choose(available()[0]??"http1")
    }catch(e){warn(e instanceof SyntaxError?"Enter a JSON object of allowed headers.":errorText(e))}
    finally{lock(false)}
  }
  onMount(()=>void run("status"))
  return <div class="two">
    <div class="stack">
      <Panel title="HTTPS request" tools={<button disabled={busy()} onClick={()=>void run("status")}>Refresh connections</button>}>
        <fieldset disabled={busy()} class="svc-unset">
          <label>HTTPS service<select onChange={e=>select(e.currentTarget.value)}>
            <For each={profiles()}>{v=><option>{v.service}</option>}</For>
          </select></label>
          <Show when={current()?.listener} fallback={<>
            <div class="two">
              <label>Service key ID<input type="number" value={key()} min="1" onInput={e=>setKey(e.currentTarget.valueAsNumber)}/></label>
              <label>Local browser port<input type="number" min="1024" max="65535" value={origin()} placeholder="CORS off" onInput={e=>setOrigin(e.currentTarget.value)}/></label>
            </div>
            <p>The optional port allows one browser origin on http://127.0.0.1. Only the host can start this listener.</p>
            <button class="primary" onClick={()=>void run("start")}>Start HTTPS listener</button>
          </>}>
            <button onClick={()=>void run("stop")}>Stop HTTPS listener</button>
          </Show>
          <div class="two">
            <label>HTTP protocol<select value={protocol()} onChange={e=>{choose(e.currentTarget.value);reset()}}>
              <For each={available()}>{v=><option value={v} selected={protocol()===v}>{modes[v]}</option>}</For>
            </select></label>
            <label>Request method<select value={method()} onChange={e=>{setMethod(e.currentTarget.value);reset()}}>
              <For each={current()?.contract.methods}>{m=><option selected={m===method()}>{m}</option>}</For>
            </select></label>
          </div>
          <label>Fixture path<select value={path()} onChange={e=>{setPath(e.currentTarget.value);reset()}}>
            <For each={current()?.contract.paths}>{m=><option selected={m===path()}>{m}</option>}</For>
          </select></label>
          <div class="cluster">
            <button onClick={()=>example("/fixture",206,{range:"bytes=0-3"})}>First four bytes</button>
            <button onClick={()=>example("/fixture",412,{"if-match":'"stale"'})}>Stale validator</button>
            <button onClick={()=>example("/redirect",307)}>Refuse redirect</button>
            <button onClick={()=>example("/broken",200)}>Invalid JSON</button>
          </div>
          <label>Request headers<textarea rows="4" value={headers()} onInput={e=>{setHeaders(e.currentTarget.value);reset()}}/></label>
          <small>Use lowercase range, if-match, if-none-match, if-range, accept-encoding and content-type.</small>
          <label>Request body<textarea rows="3" value={body()} onInput={e=>{setBody(e.currentTarget.value);reset()}}/></label>
          <label>Expected status<input type="number" min="100" max="599" value={status()} onInput={e=>{expect(e.currentTarget.valueAsNumber);reset()}}/></label>
          <button class="primary" disabled={!current()?.listener} onClick={()=>void run("play")}>Send HTTPS request</button>
        </fieldset>
        <Show when={issue()}><p role="alert">{issue()}</p></Show>
      </Panel>
    </div>
    <div class="stack">
      <Panel title="Connection diagnostics">
        <Show when={current()?.listener} fallback={<p>Stopped. Start the listener to create a temporary certificate.</p>}>{v=><>
          <code class="svc-command">https://127.0.0.1:{v().port}</code>
          <p>TLS 1.3 · {v().http1} HTTP/1.1 · {v().http2} HTTP/2 · {v().invalid_tls} invalid handshakes</p>
          <p>{v().transfers} transfers · {v().cancelled} cancelled · {v().origin??"CORS off"}</p>
          <small>Certificate SHA-256</small><code class="svc-command">{v().fingerprint}</code>
        </>}</Show>
      </Panel>
      <Panel title="Single-hop response">
        <Show when={result()} fallback={<p>Send a request to inspect the headers, status and body. Redirects stop at the first response.</p>}>{v=><>
          <strong role="status">{v().passed?"Status matched":"Status mismatch"} · HTTP {v().status}</strong>
          <p>{v().bytes} bytes · {v().sets_cookie?"Cookie offered":"No cookie offered"}</p>
          <pre>{pretty(v().headers)}</pre>
          <pre>{v().text??"Binary or large response"}</pre>
        </>}</Show>
      </Panel>
    </div>
  </div>
}
