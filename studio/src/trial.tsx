import {For,Show,createSignal,createResource,createMemo} from "solid-js"
import {Api,errorText,label} from "./api"
import {Icon} from "./icons"
import type {Section} from "./sections"

type Reply={status:number;text:string|null;finish:string|null;problem:string|null}
const hints:Record<number,string>={
  401:"This key expired. Choose a current test key.",
  403:"Check the key’s provider and generation access.",
  404:"Activate this model and allow it on the selected test key.",
  409:"Activate a matching rule in Scenarios.",
  429:"Rate limited. Wait a second and send the same message again."
}
export default function Trial(p:{api:Api;demo:boolean;go:(to:Section)=>void;start:()=>void;close:()=>void}){
  const [options,{refetch}]=createResource(async()=>{
    const [catalog,keys]=await Promise.all([p.api.get("catalog"),p.api.get("keys")])
    return {models:catalog.catalog.models.filter(m=>m.provider==="openai"&&m.lifecycle!=="retired"),
        keys:keys.keys.filter(k=>!k.provider||k.provider==="openai")}
  })
  const [selectedModel,selectModel]=createSignal("")
  const [selectedKey,selectKey]=createSignal(0)
  const [prompt,edit]=createSignal("Hello")
  const [reply,setReply]=createSignal<Reply>()
  const [error,fail]=createSignal("")
  const [busy,working]=createSignal(false)
  const model=createMemo(()=>{
    const models=options()?.models??[]
    return models.find(m=>m.id===selectedModel())?.id??models.find(m=>m.id==="demo-a")?.id??models[0]?.id
  })
  const key=createMemo(()=>{
    const keys=options()?.keys??[]
    return keys.find(k=>k.id===selectedKey())?.id??keys[0]?.id
  })
  function clear(){setReply(undefined);fail("")}
  async function send(e:SubmitEvent){
    e.preventDefault()
    if(!model()||!key()||busy()||!prompt().trim())return
    p.start()
    working(true)
    clear()
    try{setReply(await p.api.post<Reply>("try-chat",{model:model(),key_id:key(),prompt:prompt()}))}
    catch(err){fail(errorText(err));void refetch()}
    finally{working(false)}
  }
  return <section class="box trial">
    <div class="pair">
      <div class="cluster"><span class="trial-icon"><Icon name="play" size={20}/></span>
        <div><h2>Try a local request</h2><small>Chat Completions · Runs on this machine</small></div>
      </div>
      <button class="bare" aria-label="Close request form" onClick={p.close}><Icon name="close"/></button>
    </div>
    <form onSubmit={send}>
      <label>Model<select disabled={busy()} value={model()} onChange={e=>{selectModel(e.currentTarget.value);clear()}}>
        <For each={options()?.models}>{m=><option value={m.id}>{m.id}</option>}</For>
      </select></label>
      <label>Test key<select disabled={busy()} value={key()} onChange={e=>{selectKey(Number(e.currentTarget.value));clear()}}>
        <For each={options()?.keys}>{k=><option value={k.id}>{k.label??"Key"} · #{k.id}</option>}</For>
      </select></label>
      <label>Message<input value={prompt()} disabled={busy()} maxLength={1000} onInput={e=>{edit(e.currentTarget.value);clear()}}/></label>
      <button type="submit" class="primary" disabled={busy()||!model()||!key()||!prompt().trim()}>
        {busy()?"Sending…":"Send request"}<Icon name="arrow" size={16}/>
      </button>
    </form>
    <div role="status">
      <Show when={!options.loading && (!model()||!key())}><p>{!model()?"Add and activate an OpenAI model in Models.":"Issue an OpenAI key in Test keys."}</p></Show>
      <Show when={error()}><p class="bad">{error()}</p></Show>
      <Show when={reply()} fallback={<Show when={!error()&&model()&&key()}>
        <p>{p.demo?"Send Hello for a greeting. Try Throttle twice to see a rate limit and a retry.":"The active scenario decides the reply. Use synthetic messages only."}</p>
      </Show>}>{r=>
        <div class="trial-result" classList={{failed:r().status>=400}}>
          <b>HTTP {r().status}</b>
          <span>{r().text??hints[r().status]??label(r().problem??r().finish??"empty response")}</span>
        </div>
      }</Show>
    </div>
    <div class="cluster">
      <button class="bare" onClick={()=>p.go("Models")}><Icon name="models" size={16}/>Manage models</button>
      <button class="bare" onClick={()=>p.go("Test keys")}><Icon name="keys" size={16}/>Manage keys</button>
      <button class="bare" onClick={()=>p.go("Scenarios")}><Icon name="scenarios" size={16}/>Edit replies</button>
      <button class="bare" onClick={()=>p.go("Providers")}><Icon name="providers" size={16}/>Connect your app</button>
      <button class="bare" onClick={()=>p.go("API Studio")}><Icon name="project" size={16}/>APIs &amp; network</button>
    </div>
  </section>
}
