import {Show, createSignal, onMount} from "solid-js"
import {type Api, errorText, every, label} from "./api"
import {Icon} from "./icons"

type State = {
  current:string
  mode:"off"|"notify"|"on"
  latest:string|null
  restart:boolean
  disabled:boolean
  checked:number
  error:string|null
}
type Action="check"|"off"|"notify"

export function useUpdates(api:Api,owner:boolean){
  const [state,set]=createSignal<State|null>(null)
  const [busy,setBusy]=createSignal(false)
  const [failure,fail]=createSignal("")
  let generation=0
  async function refresh(){
    const id=++generation
    try{
      const data=await api.read<State|null>("updates")
      if(id===generation)set(data)
    }catch{/* Older servers do not advertise updates. */}
  }
  async function change(action:Action){
    if(busy())return
    generation++
    setBusy(true)
    fail("")
    try{set(await api.post<State>("updates",{action}))}
    catch(err){fail(errorText(err));await refresh()}
    finally{setBusy(false)}
  }
  if(owner){
    onMount(()=>void refresh())
    // Read only the local cache while a startup check may be in progress.
    let polls=0
    every(3000,()=>{
      const s=state()
      if(++polls<=40 && !busy() && s && !s.disabled && s.mode!=="off" && !s.restart)void refresh()
    })
  }
  return {state,busy,failure,change}
}

type Updates=ReturnType<typeof useUpdates>
export function UpdateNotice(p:{updates:Updates;settings:()=>void}){
  const [dismissed,dismiss]=createSignal("")
  const current=()=>{
    const s=p.updates.state()
    return s?.latest && !s.disabled && (s.mode!=="off"||s.restart) && dismissed()!==s.latest+String(s.restart) ? s : null
  }
  return <Show when={current()}>{s=>
    <div class="release-note pair" role="status">
      <div class="cluster"><Icon name="download"/><b>AntiGem {s().latest} {s().restart?"installed":"available"}</b>
        <span>{s().restart?"Restart when ready.":"Run antigem-mock update to install."}</span></div>
      <div class="cluster"><button onClick={p.settings}>Update settings</button>
        <button class="bare" aria-label="Dismiss update" onClick={()=>dismiss(s().latest+String(s().restart))}><Icon name="close"/></button></div>
    </div>
  }</Show>
}

export function UpdateSettings(p:{updates:Updates}){
  const u=p.updates
  return <Show when={u.state()}>{s=>
    <section class="box card">
      <div class="paneltop"><h2>Software updates</h2><span class="tag">v{s().current}</span></div>
      <div class="inset">
        <Show when={!s().disabled} fallback={<p>Updates are disabled for this session. No checks will run.</p>}>
          <p>{s().mode==="off"?"Automatic checks are off.":s().mode==="on"?"New versions install in the background at startup.":"At startup, check GitHub once a day and notify me here."}</p>
          <Show when={s().latest}><b>v{s().latest} {s().restart?"installed. Restart when ready.":"available. Run antigem-mock update to install."}</b></Show>
          <div class="cluster">
            <button class="primary" disabled={u.busy()} onClick={()=>void u.change("check")}><Icon name="download"/>Check now</button>
            <button disabled={u.busy()} onClick={()=>void u.change(s().mode==="off"?"notify":"off")}>{s().mode==="off"?"Enable notifications":"Disable automatic updates"}</button>
          </div>
          <small role="status">{u.busy()?"Saving or checking…":u.failure()||(
            s().error?label(s().error!):s().checked?"Last checked "+new Date(s().checked*1000).toLocaleString()+(s().latest?"":" · Up to date"):"No checks yet")}</small>
          <small>Allow automatic installation from the terminal with <code>antigem-mock update auto on</code>.</small>
        </Show>
      </div>
    </section>
  }</Show>
}
