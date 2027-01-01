import {For,Show,createSignal,onMount} from "solid-js"
import {errorText,type Api} from "./api"
import {Panel} from "./sections"
import {operation,type Dict} from "./service-types"

type Action="create"|"clone"|"pull"|"push"
type Side="base"|"local"|"remote"
type Path={path:string}&Partial<Record<Side,string>>
type Fetch={fetch:string;local:string;remote:string;local_branch:string;branch:string;relation:string;private:boolean;protected:boolean;
  paths:Path[];objects:{id:string;conflict:boolean}[]}
type Review={direction:Action;review:string;account:string;repository:string;branch:string;local:string;remote:string;private:boolean;
  checks:{commits?:{commit:string;subject:string;changed:number}[];suite?:{cases:unknown[]}}}
type State={profile:{account:string;repository:string;branches:string[];push:boolean;create:boolean};selected?:string;disabled:boolean;revoked:boolean;
  observed?:Fetch;pending?:Review;receipt?:{direction:Action;tip:string;branch:string;recovered:boolean}}
const titles:Record<Action,string>={create:"Create private repository",clone:"Clone design",pull:"Pull changes",push:"Push commit"}

export default function Sync(p:{api:Api;reload:()=>Promise<void>;localBusy:boolean}){
  const [state,set]=createSignal<State>()
  const [branch,choose]=createSignal("")
  const [issue,warn]=createSignal("")
  const [busy,lock]=createSignal(false)
  const [text,show]=createSignal<{path:string;side:Side;body:string;next?:number}>()
  const call=<T,>(op:string,args:Dict={})=>operation<T>(p.api,{action:"sync_"+op,...args})
  async function refresh(){
    const next=await call<State>("status")
    set(next)
    choose(next.selected??next.profile.branches[0]??"")
  }
  function run(op:string,args:Dict={}){
    if(busy())return
    lock(true);warn("");show(undefined)
    void (async()=>{
      try{
        if(op!=="status")await call(op,args)
        await refresh()
        if(op==="apply")await p.reload()
      }catch(e){
        warn(errorText(e))
        await refresh().catch(()=>{})
      }finally{lock(false)}
    })()
  }
  function read(path:string,side:Side,offset=0){
    lock(true);warn("")
    void call<{text:string;next?:number}>("file",{fetch:state()!.observed!.fetch,path,side,offset})
      .then(data=>show({path,side,body:data.text,next:data.next})).catch(e=>warn(errorText(e))).finally(()=>lock(false))
  }
  function available(f:Fetch):Action[]{
    const profile=state()!.profile
    if(f.relation==="missing"&&profile.create)return ["create"]
    if(f.relation==="empty_local")return ["clone"]
    if(f.relation==="behind")return ["pull"]
    if(["ahead","new_branch"].includes(f.relation)&&!f.protected&&profile.push)return ["push"]
    return []
  }
  onMount(()=>run("status"))
  return <Panel title="GitHub synchronization" tools={<button disabled={busy()} onClick={()=>run("status")}>Reload status</button>}>
    <Show when={issue()}><p role="alert">{issue()} · Check the observed tip before retrying.</p></Show>
    <Show when={state()}>{s=><>
      <div class="svc-strip"><b>{s().profile.repository}</b><small>Account {s().profile.account} · Host broker</small></div>
      <Show when={!s().disabled} fallback={<p role="status">{s().revoked?"Disconnected · Access revoked":"Disabled locally · Retry revocation at the broker"}</p>}>
        <p>Only an explicit fetch contacts the broker to compare branches. Applying a reviewed transfer leaves the running service unchanged.</p>
        <div class="cluster">
          <label>Destination branch<select value={branch()} disabled={busy()||!!s().pending} onChange={e=>choose(e.currentTarget.value)}>
            <For each={s().profile.branches}>{id=><option value={id}>{id}</option>}</For></select></label>
          <button disabled={busy()||!!s().pending} onClick={()=>run("select",{repository:s().profile.repository,branch:branch()})}>Select destination</button>
          <button disabled={busy()||!!s().pending||s().selected!==branch()} onClick={()=>run("fetch")}>Fetch remote</button>
        </div>
        <Show when={s().observed}>{f=><>
          <b>{f().relation.replaceAll("_"," ")} · {f().branch} · {f().private?"Private":"Public"}{f().protected?" · Protected":""}</b>
          <small>Local {f().local_branch} · {f().local||"empty"}</small>
          <small>Remote {f().branch} · {f().remote||"empty"}</small>
          <Show when={f().relation==="diverged"}><p role="alert">Both branches changed. Keep both commits. Select a new approved destination branch and fetch again to review a separate push.</p></Show>
          <Show when={f().protected}><p>The broker protects this branch. Choose a separate destination for changes.</p></Show>
          <For each={f().objects}>{o=><div class="svc-item"><code>{o.id}</code><small>{o.conflict?"Concurrent edits":"Changed"}</small></div>}</For>
          <details>
            <summary>{f().paths.length} different paths</summary>
            <For each={f().paths}>{file=><div class="svc-item"><code>{file.path}</code>
              <For each={["base","local","remote"] as Side[]}>{side=><Show when={file[side]}>
                <button disabled={busy()} onClick={()=>read(file.path,side)}>{side}</button>
              </Show>}</For>
            </div>}</For>
          </details>
          <Show when={text()}>{t=><>
            <b>{t().side} · {t().path}</b><pre>{t().body}</pre>
            <Show when={t().next}><button disabled={busy()} onClick={()=>read(t().path,t().side,t().next)}>Read next page</button></Show>
          </>}</Show>
          <Show when={!s().pending}>
            <For each={available(f())}>{direction=>
              <button disabled={busy()||p.localBusy||branch()!==f().branch} onClick={()=>run("prepare",{direction,fetch:f().fetch})}>Review {direction}</button>
            }</For>
          </Show>
        </>}</Show>
        <Show when={s().pending}>{r=><>
          <b>{r().account} · {r().repository} · {r().branch} · {r().private?"Private":"Public"}</b>
          <small>Review {r().review} · Valid for two minutes</small>
          <For each={r().checks.commits}>{item=><div><b>{item.subject}</b><small> · {item.commit} · {item.changed} paths</small></div>}</For>
          <Show when={r().checks.suite}>{suite=><p>Verified portable design · {suite().cases.length} saved cases</p>}</Show>
          <div class="cluster">
            <button disabled={busy()} onClick={()=>run("cancel",{review:r().review})}>Cancel transfer</button>
            <button class="primary" disabled={busy()||p.localBusy} onClick={()=>run("apply",{review:r().review})}>{titles[r().direction]}</button>
          </div>
        </>}</Show>
      </Show>
      <Show when={s().receipt}>{r=><small role="status">Confirmed {r().direction} · {r().branch} · {r().tip||"empty repository"}{r().recovered?" · Recovered after a lost reply":""}</small>}</Show>
      <Show when={!s().revoked}><button disabled={busy()} onClick={()=>run("disconnect")}>Disconnect and revoke</button></Show>
    </>}</Show>
  </Panel>
}
