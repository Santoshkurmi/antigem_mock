import {For,Show,createMemo,createSignal,onMount} from "solid-js"
import {Context,Panel} from "./sections"
import {download,errorText,label} from "./api"
import {pretty} from "./doc"

type Case={account:string;provider:string;version:string;fault:string;temperature_milli:number}
type Row={id:string;case:Case;status:string;virtual_ms:number;attempts:string[];failed_turns:string[];trace:string}
type Result={title:string;seed:number;pack:string;suite:string;cases:Row[];total:number;interrupted:boolean;checksum:string}
type State={revision:number;report:Result|null;running:boolean;serving:boolean}
type Input={suite:string;pack:string}
type Coverage={eligible_pairs:number;covered_pairs:number;missing_mandatory:string[];attempts:number;excluded:number}
type Compare={match:boolean;changed:string[];first?:string;same_plan:boolean;same_pack:boolean}
const key="runner-input"
function artifact(filename:string,mime:string,data:string){
  const a=document.createElement("a")
  a.href=URL.createObjectURL(new Blob([data],{type:mime}))
  a.download=filename
  a.click()
  setTimeout(()=>URL.revokeObjectURL(a.href),1000)
}
function localReport(report:Result){
  const section=<main>
    <h1>{report.title}</h1>
    <p>Seed {report.seed} · {report.cases.length} of {report.total} cases · {report.interrupted?"Interrupted":"Complete"}</p>
    <p>Report checksum <code>{report.checksum}</code></p>
    <table><caption>Logical replay outcomes</caption>
      <thead><tr><For each={["Case","Provider","Version","Account","Temperature (milli)","Fault","Result","Attempts","Virtual ms","Trace"]}>{field=><th scope="col">{field}</th>}</For></tr></thead>
      <tbody><For each={report.cases}>{row=><tr>
        <th scope="row">{row.id}</th><td>{row.case.provider}</td><td>{row.case.version}</td><td>{row.case.account}</td>
        <td>{row.case.temperature_milli}</td><td>{label(row.case.fault)}</td><td>{label(row.status)}</td>
        <td>{row.attempts.join(", ")}</td><td>{row.virtual_ms}</td><td><code>{row.trace}</code></td>
      </tr>}</For></tbody>
    </table>
    <p>Replay a case with the reviewed inputs using <code>antigem-mock test replay SUITE PACK CASE</code>.</p>
  </main>
  const head='<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src \'none\';style-src \'unsafe-inline\'"><title>Offline test report</title><style>body{font:1rem/1.5 system-ui;margin:2rem;color:#19233a}table{border-collapse:collapse}td,th{padding:.5rem;border:1px solid #acc;text-align:left}code{overflow-wrap:anywhere}caption{font-size:1.3rem;padding:1rem}</style></head><body>'
  artifact("report.html","text/html",head+(section as HTMLElement).outerHTML+"</body></html>")
}
export default function Results(p:Context){
  const [input,setInput]=createSignal<Input>(p.api.drafts.get(key) as Input??{suite:"",pack:""})
  const [state,setState]=createSignal<State>()
  const [plan,setPlan]=createSignal<{cases:{id:string;mandatory:boolean}[];eligible_pairs:number;excluded:number}>()
  const [coverage,cover]=createSignal<Coverage>()
  const [baseline,keep]=createSignal<Result>()
  const [diff,compare]=createSignal<Compare>()
  const [chosen,select]=createSignal("")
  const [marks,save]=createSignal<string[]>([])
  const [busy,wait]=createSignal(false)
  const [error,warn]=createSignal("")
  const [notice,say]=createSignal("")
  const [limit,until]=createSignal(0)
  const report=()=>state()?.report
  const selected=createMemo(()=>report()?.cases.find(row=>row.id===chosen()))
  const failed=()=>report()?.cases.filter(r=>r.status!=="passed").length??0
  function edit(patch:Partial<Input>){
    const next={...input(),...patch};setInput(next);p.api.drafts.set(key,next);setPlan(undefined);cover(undefined);say("")
  }
  async function refresh(){
    const live=await p.api.read<State>("runner")
    setState(live)
    if(live.report&&!selected())select(live.report.cases.find(r=>r.status!=="passed")?.id??live.report.cases[0]?.id??"")
  }
  async function act(fn:()=>Promise<void>){
    if(busy())return
    wait(true);warn("");say("")
    try{await fn()}catch(e){warn(errorText(e))}
    finally{wait(false)}
  }
  onMount(()=>void act(refresh))
  function invoke<T>(command:unknown){
    return p.api.post<T>("runner",'{"expected":'+(state()?.revision??0)+',"command":'+JSON.stringify(command)+',"suite":'+input().suite+',"pack":'+input().pack+'}')
  }
  async function run(resume?:Result){
    const current=await invoke<Result>({action:"run",until:!resume&&limit()?limit():undefined,resume})
    await refresh()
    if(report()?.checksum!==current.checksum)throw Error("stale report")
    cover(await invoke<Coverage>({action:"coverage",report:current}))
    compare(undefined);save([])
  }
  async function exported(result:Result,format:string){
    const data=await p.api.post<{content:string}>("runner",{command:{action:"export",report:result,format}})
    artifact(format==="junit"?"report.xml":"spans.json",format==="junit"?"application/xml":"application/json",data.content)
  }
  const ready=()=>!busy()&&!!input().pack&&!!input().suite
  return <div class="stack">
    <Panel title="Logical pack replay" tools={<button disabled={busy()} onClick={()=>void act(refresh)}>Refresh report</button>}>
      <p>Run a reviewed synthetic pack in fresh logical cases. A dry run checks coverage before execution. This exercise uses no live provider.</p>
      <div class="cluster">
        <button disabled={busy()} onClick={()=>void act(async()=>{
          const example=await p.api.post<{pack:unknown;suite:unknown}>("runner",{command:{action:"example"}})
          edit({pack:pretty(example.pack),suite:pretty(example.suite)})
        })}>Load suite example</button>
        <label>Reviewed pack<input type="file" accept=".json,application/json" disabled={busy()} onChange={e=>{
          const f=e.currentTarget.files?.[0];e.currentTarget.value=""
          if(f)void act(async()=>{if(f.size>750000){warn("Pack exceeds 750,000 bytes.");return}
            edit({pack:new TextDecoder("utf-8",{fatal:true}).decode(await f.arrayBuffer())})})
        }}/></label>
      </div>
      <label>Test matrix<textarea class="code-input" rows={10} value={input().suite} disabled={busy()} spellcheck={false} onInput={e=>edit({suite:e.currentTarget.value})}/></label>
      <div class="cluster">
        <label class="narrow">Pause after<input type="number" min="0" max="128" value={limit()} onInput={e=>until(e.currentTarget.valueAsNumber)}/></label>
        <button disabled={!ready()} onClick={()=>void act(async()=>{setPlan(await invoke<NonNullable<ReturnType<typeof plan>>>({action:"dry_run"}))})}>Dry run</button>
        <button class="primary" disabled={!ready()||!plan()} onClick={()=>void act(()=>run())}>Run suite</button>
        <Show when={busy()||state()?.running}><button onClick={()=>void p.api.post("runner",{expected:state()?.revision,command:{action:"cancel"}}).catch(e=>warn(errorText(e)))}>Stop after case</button></Show>
      </div>
      <Show when={plan()}>{v=><small role="status">{v().cases.length} selected cases · {v().cases.filter(c=>c.mandatory).length} mandatory · {v().eligible_pairs} eligible pairs · {v().excluded} excluded combinations</small>}</Show>
      <Show when={error()}><p class="warning" role="alert">{error()}. Check the input or refresh the report.</p></Show>
      <Show when={notice()}><b role="status">{notice()}</b></Show>
    </Panel>
    <Show when={report()}>{result=><>
      <Panel title={result().title}>
        <div class="cluster"><b role="status">{result().interrupted?"Interrupted":failed()?"Failures detected":"All cases passed"}</b>
          <span>{result().cases.length}/{result().total} completed · {failed()} failed · seed {result().seed}</span></div>
        <Show when={coverage()}>{c=><p>{c().covered_pairs}/{c().eligible_pairs} pairs covered · {c().attempts} attempts · {c().missing_mandatory.length} mandatory outstanding</p>}</Show>
        <div class="cluster">
          <Show when={result().interrupted}><button disabled={!ready()} onClick={()=>void act(()=>run(result()))}>Resume suite</button></Show>
          <button onClick={()=>download("report.json",result())}>Save JSON</button>
          <button onClick={()=>localReport(result())}>Save accessible report</button>
          <button onClick={()=>void act(()=>exported(result(),"junit"))}>Save JUnit</button>
          <button onClick={()=>void act(()=>exported(result(),"spans"))}>Save spans</button>
          <button onClick={()=>{keep(result());compare(undefined);say("Comparison baseline saved")}}>Keep baseline</button>
          <Show when={baseline()}><button disabled={busy()} onClick={()=>void act(async()=>{
            compare(await p.api.post<Compare>("runner",{command:{action:"compare",left:baseline(),right:result()}}))
          })}>Compare reports</button></Show>
        </div>
        <Show when={diff()}>{v=><p role="status">{v().match?"Identical reports":v().changed.length+" changed cases"} · {v().same_pack?"Same pack":"Pack changed"} · {v().same_plan?"Same matrix":"Matrix changed"}</p>}</Show>
      </Panel>
      <div class="two">
        <Panel title="Case index">
          <div class="suite-list"><For each={result().cases}>{r=>
            <button class="suite-row" aria-pressed={chosen()===r.id} onClick={()=>select(r.id)}>
              <code>{r.id}</code><small>{r.case.provider} · {r.case.account}</small><b classList={{bad:r.status!=="passed"}}>{label(r.status)}</b>
            </button>
          }</For></div>
        </Panel>
        <Panel title="Case trace">
          <Show when={selected()}>{r=><>
            <code class="break">{r().id}</code>
            <p>{r().case.provider} · {r().case.version} · temperature {r().case.temperature_milli/1000} · {label(r().case.fault)}</p>
            <p>Attempts · {r().attempts.map(label).join(" → ")} · {r().virtual_ms} virtual ms</p>
            <code class="break">{r().trace}</code>
            <Show when={r().failed_turns.length}><p>Failed turns · {r().failed_turns.join(", ")}</p></Show>
            <pre>antigem-mock test replay SUITE PACK {r().id}</pre>
            <div class="cluster">
              <button disabled={marks().includes(r().id)} onClick={()=>save([...marks(),r().id])}>Bookmark case</button>
              <button disabled={!ready()} onClick={()=>void act(async()=>{
                const row=await invoke<Row>({action:"replay",id:r().id})
                say(row.trace===r().trace?"Replay matched":"Replay diverged")
              })}>Replay case</button>
              <Show when={r().status!=="passed"}><button disabled={!ready()} onClick={()=>void act(async()=>{
                download("reduced-suite.json",await invoke({action:"minimize",id:r().id}))
              })}>Reduce failure</button></Show>
            </div>
            <Show when={marks().length}><b>Bookmarks</b><For each={marks()}>{id=><button onClick={()=>select(id)}>{id}</button>}</For></Show>
          </>}</Show>
        </Panel>
      </div>
    </>}</Show>
  </div>
}
