import {For,Show,createSignal,onMount} from "solid-js"
import {errorText,type Api} from "./api"
import {operation,type Dict} from "./service-types"
import {Panel} from "./sections"
import Sync from "./service-sync"

type Change={path:string;change:string;bytes:number;before?:string;after?:string}
type Stage={review:string;tree:string;paths:string[];message:string;complete:boolean}
type Plan={plan:string;digest:string;base:string;branch:string;paths:Change[];affected:string[];objects:{path:string;changed_fields:string[]}[];stage?:Stage;seeds:boolean;script?:string}
type Status={broker:boolean;initialized:boolean;label:string;root:string;folder:string;branch:string;head:string;pending?:Plan;history:string[];receipt?:{commit:string}}
type Page={next?:number;text:string;sha256:string}

export default function Git(p:{api:Api;revision:number;active:boolean}){
  const [state,set]=createSignal<Status>()
  const [busy,lock]=createSignal(false)
  const [notice,say]=createSignal("")
  const [error,warn]=createSignal("")
  const [seed,seeds]=createSignal(false)
  const [slot,save]=createSignal("")
  const [script,source]=createSignal("")
  const [branch,name]=createSignal("")
  const [message,edit]=createSignal("")
  const [filter,search]=createSignal("")
  const [selected,select]=createSignal<string[]>([])
  const [file,show]=createSignal<{name:string;before:boolean;data:Page}>()
  const [copy,destination]=createSignal("")
  const [revision,choose]=createSignal("")
  const pending=()=>state()?.pending
  const invoke=<T,>(key:string,args:Dict={})=>operation<T>(p.api,{action:"git_"+key,...args})
  async function work(job:()=>Promise<void>){
    if(busy())return
    lock(true);warn("");say("")
    try{await job()}catch(e){warn(errorText(e))}
    finally{lock(false)}
  }
  async function reload(){
    const value=await invoke<Status>("status")
    set(value);show(undefined);search("");choose(value.head)
    select(value.pending?.stage?.paths??[])
    edit(value.pending?.stage?.message??"")
  }
  const change=(key:string,args:Dict,success:string)=>void work(async()=>{
    await invoke(key,args)
    await reload()
    say(success)
  })
  const read=(path:string,before:boolean,offset=0)=>void work(async()=>{
    const data=await invoke<Page>("file",{plan:pending()!.plan,path,before,offset})
    show({name:path,before,data})
  })
  onMount(()=>void work(reload))
  return <div class="stack">
    <Panel title="Local repository" tools={<button disabled={busy()} onClick={()=>void work(reload)}>Refresh Git</button>}>
      <Show when={error()}><p role="alert">{error()}</p></Show>
      <Show when={notice()}><p role="status">{notice()}</p></Show>
      <Show when={state()} fallback={<p>Choose a trusted repository at launch with <code>--service-git DIRECTORY</code>. Add <code>--git-folder mocks</code> to keep the project inside an existing app.</p>}>{s=>
        <>
          <div><b>{s().label}/{s().folder}</b><small> · Root {s().root.slice(0,12)}</small></div>
          <Show when={s().initialized} fallback={<button disabled={busy()} onClick={()=>change("init",{root:s().root},"Repository initialized")}>Initialize repository</button>}>
            <div class="svc-strip"><b>{s().branch}</b><code>{s().head||"No commits yet"}</code></div>
            <Show when={s().receipt}>{r=><small>Last local commit · {r().commit}</small>}</Show>
            <Show when={!pending()}>
              <Show when={s().head}>
                <div class="cluster"><label>New branch<input value={branch()} onInput={e=>name(e.currentTarget.value)}/></label>
                  <button disabled={busy()||!branch()} onClick={()=>change("branch",{base:s().head,branch:branch()},"Branch selected")}>Create branch</button></div>
              </Show>
              <Show when={p.active} fallback={<p>Activate the design you want to export.</p>}>
                <p>Review the active design, regenerated documentation and handoff. Local data, permissions and credentials stay here.</p>
                <label>Collections and tests from slot (optional)<input value={slot()} onInput={e=>save(e.currentTarget.value)}/></label>
                <label>Approved script ID (optional, saved disabled)<input value={script()} onInput={e=>source(e.currentTarget.value)}/></label>
                <label class="svc-check"><input type="checkbox" checked={seed()} onChange={e=>seeds(e.currentTarget.checked)}/>Include reviewed synthetic seeds</label>
                <button class="primary" disabled={busy()} onClick={()=>change("plan",{options:{expected:p.revision,seeds:seed(),slot:slot()||undefined,script:script()||undefined}},"Export compared with the current branch")}>Compare export</button>
              </Show>
            </Show>
          </Show>
        </>
      }</Show>
    </Panel>
    <Show when={pending()}>{plan=>
      <Panel title="Review files" tools={<button disabled={busy()} onClick={()=>change("cancel",{plan:plan().plan},"Staging cleared")}>Discard plan</button>}>
        <b>{plan().paths.length} changed files · {plan().branch} · {plan().seeds?"Seeds included":"No seeds"}{plan().script?" · Disabled script "+plan().script:""}</b>
        <small>Base {plan().base||"empty tree"} · Export {plan().digest}</small>
        <For each={plan().objects}>{o=><small>{o.path} · {o.changed_fields.join(", ")}</small>}</For>
        <Show when={plan().affected.length}><details><summary>{plan().affected.length} affected operations</summary><code>{plan().affected.join(" · ")}</code></details></Show>
        <Show when={plan().paths.length} fallback={<p>This design matches the saved export.</p>}>
          <div class="cluster"><label>Filter changes<input type="search" value={filter()} onInput={e=>search(e.currentTarget.value)}/></label>
            <button onClick={()=>select(plan().paths.map(c=>c.path))}>Select all changes</button><button onClick={()=>select([])}>Clear selection</button>
          </div>
          <For each={plan().paths.filter(c=>c.path.includes(filter()))}>{c=>
            <div class="svc-item">
              <label class="svc-check"><input type="checkbox" checked={selected().includes(c.path)} onChange={e=>select(e.currentTarget.checked?[...selected(),c.path]:selected().filter(k=>k!==c.path))}/><code>{c.path}</code></label>
              <small>{c.change} · {c.bytes} bytes</small>
              <Show when={c.before}><button disabled={busy()} onClick={()=>read(c.path,true)}>Before</button></Show>
              <Show when={c.after}><button disabled={busy()} onClick={()=>read(c.path,false)}>After</button></Show>
            </div>
          }</For>
          <Show when={file()}>{f=><>
            <b>{f().name} · {f().before?"Before":"After"}</b><small>SHA-256 {f().data.sha256}</small>
            <pre>{f().data.text}</pre>
            <Show when={f().data.next}><button disabled={busy()} onClick={()=>read(f().name,f().before,f().data.next)}>Next page</button></Show>
          </>}</Show>
          <label>Commit message<input maxlength={180} value={message()} onInput={e=>edit(e.currentTarget.value)}/></label>
          <div class="cluster"><button disabled={busy()||!message().trim()||!selected().length}
            onClick={()=>change("stage",{plan:plan().plan,paths:selected(),message:message()},"Private stage updated")}>Stage selected</button><small>{selected().length} selected</small></div>
          <Show when={plan().stage}>{s=>
            <div class="stack">
              <b>Staged · {s().message}</b>
              <small>Tree {s().tree} · Review {s().review}</small>
              <details><summary>{s().paths.length} staged paths</summary><For each={s().paths}>{path=><div><code>{path}</code></div>}</For></details>
              <Show when={s().complete} fallback={<p>Stage every change to keep the design and generated files together.</p>}>
                <button class="primary" disabled={busy()||message()!==s().message||selected().length!==s().paths.length}
                  onClick={()=>change("commit",{review:s().review},"Committed locally")}>Commit reviewed tree</button>
              </Show>
            </div>
          }</Show>
        </Show>
      </Panel>
    }</Show>
    <Show when={state()?.initialized&&state()?.broker}>
      <Sync api={p.api} reload={reload} localBusy={busy()||!!pending()}/>
    </Show>
    <Show when={state()?.history.length}>
      <Panel title="Recent history">
        <p>Restore a verified design into a new slot under the service root. The active design and branch stay unchanged.</p>
        <label>Commit to restore<select value={revision()} onChange={e=>choose(e.currentTarget.value)}><For each={state()!.history}>{commit=><option value={commit}>{commit}</option>}</For></select></label>
        <label>New slot<input value={copy()} onInput={e=>destination(e.currentTarget.value)}/></label>
        <button disabled={busy()||!copy()||!revision()} onClick={()=>change("restore",{commit:revision(),slot:copy()},"Restored a separate copy")}>Restore copy</button>
      </Panel>
    </Show>
  </div>
}
