import {For,Show,batch,createMemo,createResource,createSignal,onCleanup,onMount} from "solid-js"
import {Row,Writes,download,errorText,label,number} from "./api"
import {Panel,Context} from "./sections"
import {pretty,obj,list,word,Source} from "./doc"
import {Icon} from "./icons"
import "./timeline.css"

type Fault={at:string;effect:string;occurrence:number;bytes?:number}
type Pause={before:string;occurrence:number;ms:number}
type Schedule={headers_ms:number;interval_ms:number;first_text_ms:number;burst:number;slice_bytes:number;split_utf8:boolean;
  heartbeat_ms:number;usage_ms:number;close_ms:number;seed:number;jitter_ms:number;pauses:Pause[];fault?:Fault|null;before_headers_close:boolean}
type Packet={id:string;kind:string;bytes:string;marker?:string}
type Frame={id:string;source?:string;marker?:string;lane:string;at_ms:number;start:number;length:number;buffered:number;
  bytes:string;digest:string;pieces:number;boundaries:number[];hex_preview:string}
type Project={schema:"antigem.stream/v1";transport:"sse"|"json";family:string;schedule:Schedule;records:Packet[];mode:"valid"|"fault";bookmarks:string[]}
type Client={text:string;thought:string;arguments:Record<string,string>;usage?:unknown;errors:string[];terminal:boolean}
type Plan={frames:Frame[];length:number;interrupted:boolean;digest:string;result:Client}
type Response={plan:Plan;timeline:unknown;document:Project}
type Observed={id:number;bytes:number;match:boolean;lost:boolean;writes?:Writes}
type Compare={same_payload:boolean;changed:string[]}
const lanes=["headers","reasoning","text","calls","usage","heartbeat","events","stop","fault","cancel","close","writes"]
const effects=["swap","duplicate","drop","unknown","invalid_json","abort_after","cut_bytes","partial_arguments"]
const ids=(a:Frame)=>[a.id,a.at_ms,a.digest,a.length,a.pieces,a.boundaries]
const savedKey="stream-project"

export default function Timeline(p:Context){
  const [doc,setDoc]=createSignal<Project>()
  const [view,setView]=createSignal<Response>()
  const [baseline,pin]=createSignal<Project>()
  const [safe,freeze]=createSignal<Project>()
  const [target,select]=createSignal(0)
  const [page,flip]=createSignal(0)
  const [comparison,compared]=createSignal<Compare>()
  const [zoom,scale]=createSignal(1)
  const [speed,rate]=createSignal(.25)
  const [cursor,move]=createSignal(0)
  const [playing,play]=createSignal(false)
  const [warning,warn]=createSignal("")
  const [notice,tell]=createSignal("")
  const [busy,wait]=createSignal(false)
  const [family,change]=createSignal("chat")
  const [format,transport]=createSignal("sse")
  const [text,write]=createSignal("First block\nSecond block 🌲\nComplete.")
  const [thought,think]=createSignal("")
  const [tool,calls]=createSignal(false)
  const [cut,limit]=createSignal(12)
  const [live,observe]=createSignal<Observed>()
  const [measuring,measure]=createSignal(false)
  const [rule,editRule]=createSignal("")
  const [armed,arm]=createSignal(false)
  const [scenario,{refetch}]=createResource(()=>p.api.read<Source>("scenario/source"))
  const [anchor,setMarker]=createSignal("")
  const [marker,find]=createSignal("")
  const [draftBytes,editBytes]=createSignal("")
  const [picked,setPicked]=createSignal<number>()
  const [detail]=createResource(picked,id=>p.api.read<Row>("requests/"+id))
  let abort:AbortController|undefined
  let ticker=0
  let upload!:HTMLInputElement
  let tape!:HTMLDivElement
  let at:number|undefined
  let dragIndex=0
  const controller=()=>doc()!
  const plan=()=>view()!.plan
  const all=()=>view()?.plan.frames??[]
  const active=createMemo(()=>all()[target()])
  const selected=()=>active()??all()[0]!
  const packet=()=>doc()?.records.find(r=>r.id===active()?.source)
  const valid=()=>controller().mode==="valid"
  const sse=()=>controller().transport==="sse"
  const scheduled=()=>controller().schedule
  const locked=()=>target()<cursor()
  const occurrences=()=>{
    const r=packet()
    if(!r)return 0
    return controller().records.slice(0,controller().records.indexOf(r)+1).filter(v=>v.kind===r.kind).length
  }
  const waitBefore=()=>scheduled().pauses.find(r=>r.before===packet()?.kind&&r.occurrence===occurrences())?.ms??0
  const range=createMemo(()=>all().slice(page(),page()+48))
  const observed=()=>detail.error?undefined:detail()?.details?.writes
  const start=()=>range()[0]?.at_ms??0
  const x=(ms:number)=>Math.max(0,ms-start())*zoom()+14
  const stop=()=>Math.max(range().at(-1)?.at_ms??0,(live()?.writes?.last_us??0)/1000)
  const span=()=>Math.max(545,Math.min(400000,x(stop())+80))
  const positions=createMemo(()=>{
    const stack=new Map<string,number>()
    return range().map((f,i)=>{
      const k=f.lane
      const pos=Math.max(x(f.at_ms),(stack.get(k)??-12)+13)
      stack.set(k,pos)
      return {id:page()+i,...{row:f,left:pos}}
    })
  })
  const anchorAt=(i:number,scroll=false)=>{
    const index=Math.min(Math.max(0,i),Math.max(0,all().length-1))
    select(index);flip(Math.floor(index/48)*48);setMarker(all()[index]?.marker??"");editBytes(all()[index]?.bytes??"")
    if(scroll)queueMicrotask(()=>tape?.querySelector<HTMLButtonElement>(`[data-index="${index}"]`)?.focus())
  }
  const pause=()=>{clearTimeout(ticker);play(false)}
  function restart(){pause();move(0);anchorAt(0);warn("");tell("")}
  function step(){
    if(cursor()>=all().length){pause();return}
    anchorAt(cursor(),playing())
    move(cursor()+1)
    if(cursor()===all().length)pause()
  }
  function begin(){
    if(cursor()===all().length)restart()
    play(true)
    const tick=()=>{
      if(!playing())return
      const ms=(all()[cursor()]?.at_ms??0)-(all()[cursor()-1]?.at_ms??0)
      ticker=window.setTimeout(()=>{step();tick()},Math.max(20,ms/speed()))
    }
    tick()
  }
  const preview=async(project:Project,fresh=false)=>{
    if(busy()||measuring())return
    pause();wait(true);warn("");tell("");arm(false)
    try{
      const data=await p.api.post<Response>("streams",{action:"preview",document:project})
      if(!fresh&&cursor()){
        for(let i=0;i<cursor();i++){
          const r=data.plan.frames[i]
          if(!r||pretty(ids(all()[i]!))!==pretty(ids(r)))throw new Error("A sent frame would change. Reset playback before this edit.")
        }
      }
      const prior=active()?.id
      batch(()=>{
        setDoc(data.document);setView(data);compared(undefined);observe(undefined);setPicked(undefined)
        if(data.document.mode==="valid")freeze(data.document)
        if(fresh){pin(data.document);restart()}else anchorAt(Math.max(0,data.plan.frames.findIndex(v=>v.id===prior)))
      })
    }catch(e){warn(e instanceof Error&&e.message.startsWith("A sent")?e.message:errorText(e))}
    finally{wait(false)}
  }
  const render=async()=>{
    warn("")
    try{
      const d=await p.api.post<Project>("streams",{action:"render",family:family(),text:text().split("\n"),
        usage:[12,9],thought:thought()||undefined,tool:tool(),transport:format()})
      await preview(d,true)
    }catch(e){warn(errorText(e))}
  }
  onMount(()=>{
    const prior=p.api.drafts.get(savedKey) as Project|undefined
    if(prior)void preview(prior,true)
    else void render()
  })
  onCleanup(()=>{
    pause();abort?.abort()
    if(doc())p.api.drafts.set(savedKey,doc())
  })
  function set(change:Partial<Schedule>){void preview({...controller(),schedule:{...scheduled(),...change}})}
  function delay(ms:number){
    const point=packet()
    if(!point||locked())return
    const group=scheduled().pauses.filter(v=>v.before!==point.kind||v.occurrence!==occurrences())
    if(ms>0)group.push({before:point.kind,occurrence:occurrences(),ms})
    set({pauses:group})
  }
  function fault(effect:string){
    const r=packet()
    if(!r||valid()||locked())return
    set({fault:{at:r.kind,occurrence:occurrences(),effect,bytes:effect==="cut_bytes"?cut():undefined}})
  }
  function markerFor(text:string){
    const r=packet()
    if(!r)return
    void preview({...controller(),records:controller().records.map(v=>v.id===r.id?{...v,marker:text||undefined}:v)})
  }
  function bookmark(){
    const id=packet()?.id
    if(!id)return
    const saved=controller().bookmarks
    void preview({...controller(),bookmarks:saved.includes(id)?saved.filter(v=>v!==id):[...saved,id]})
  }
  function jump(text:string){
    const index=all().findIndex((r,i)=>r.marker===text||r.source===text||String(i+1)===text)
    if(index<0){warn("No such event or marker.");return}
    anchorAt(index,true)
  }
  async function wire(){
    pause();measure(true);warn("");observe(undefined)
    abort=new AbortController()
    const pieces:Uint8Array[]=[]
    let id=0,count=0,lost=false
    try{
      const res=await p.api.playStream(controller(),abort.signal)
      id=Number(res.headers.get("x-mock-request-id"))
      const reader=res.body!.getReader()
      try{
        for(;;){
          const {value,done}=await reader.read()
          if(done)break
          count+=value.length
          if(count>1024*1024)throw new Error()
          pieces.push(value)
        }
      }catch{lost=true}
      const raw=new Uint8Array(count)
      let offset=0
      for(const piece of pieces){raw.set(piece,offset);offset+=piece.length}
      const hash=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",raw))).map(n=>n.toString(16).padStart(2,"0")).join("")
      let writes:Writes|undefined
      for(let i=0;i<15;i++){
        const r=await p.api.read<Row>("requests/"+id)
        writes=r.details?.writes
        if(writes)break
        await new Promise(resolve=>setTimeout(resolve,40))
      }
      observe({id,bytes:count,lost,match:hash===plan().digest&&lost===plan().interrupted,writes})
    }catch(e){warn(abort?.signal.aborted?"Test transfer canceled.":errorText(e))}
    finally{measure(false)}
  }
  const diff=async()=>{
    try{compared(await p.api.post<Compare>("streams",{action:"compare",document:doc(),baseline:baseline()}))}
    catch(e){warn(errorText(e))}
  }
  const publish=async()=>{
    try{
      await p.api.post("streams",{action:"publish",expected:scenario()?.revision,document:doc(),rule:rule()})
      await refetch();p.refresh();tell("Schedule published.");arm(false)
    }catch(e){warn(errorText(e))}
  }
  function numeric(key:"headers_ms"|"interval_ms"|"first_text_ms"|"jitter_ms"|"heartbeat_ms"|"burst"|"slice_bytes"|"usage_ms"|"close_ms"|"seed",title:string){
    return <label>{title}<input type="number" min="0" value={scheduled()[key]} onChange={e=>{const n=e.currentTarget.valueAsNumber;e.currentTarget.value=String(scheduled()[key]);set({[key]:n})}}/></label>
  }
  async function load(){
    const file=upload.files?.[0]
    upload.value=""
    if(!file)return
    try{
      if(file.size>900000)throw new Error()
      const loaded=JSON.parse(await file.text())
      await preview(loaded,true)
    }catch{warn("Choose a valid stream project.")}
  }

  return <div class="stack streams">
    <Show when={warning()}><div class="warning" role="alert">{warning()}</div></Show>
    <Show when={notice()}><div class="banner" role="status">{notice()}</div></Show>
    <div class="box inset stack tight">
      <div class="pair rail">
        <div class="cluster">
          <select aria-label="Sample API" value={family()} onChange={e=>{change(e.currentTarget.value);think("");calls(false)}}>
            <option value="chat">Chat</option><option value="responses">Responses</option><option value="messages">Messages</option><option value="gemini">Gemini</option>
          </select>
          <select aria-label="Transport" value={format()} onChange={e=>transport(e.currentTarget.value)}>
            <option value="sse">SSE</option><option value="json">JSON</option>
          </select>
          <button disabled={busy()||measuring()} onClick={()=>void render()}>Render sample</button>
        </div>
        <div class="cluster">
          <input type="file" aria-label="Stream file" ref={upload} hidden accept=".json" onChange={()=>void load()}/>
          <button onClick={()=>upload.click()}>Import</button>
          <button disabled={!doc()} onClick={()=>download("schedule.json",doc())}>Save project</button>
          <button disabled={!view()} onClick={()=>download("delivery.json",view()?.timeline)}><Icon name="download"/>Export timeline</button>
        </div>
      </div>
      <details><summary>Sample content and tools</summary>
        <div class="formgrid">
          <label>One block per line<textarea rows="4" value={text()} onInput={e=>write(e.currentTarget.value)}/></label>
          <div class="stack tight">
            <Show when={family()!=="chat"}><label>Thought summary<input value={thought()} onInput={e=>think(e.currentTarget.value)}/></label></Show>
            <Show when={family()!=="gemini"}><label class="check"><input type="checkbox" checked={tool()} onChange={e=>calls(e.currentTarget.checked)}/>Include a read_note proposal</label></Show>
            <small>Use Render sample to start a fresh playhead. Tool calls and thinking use separate demo capability profiles.</small>
          </div>
        </div>
      </details>
    </div>
    <Show when={view()&&doc()}>
      <div class="box sequencer">
        <div class="paneltop">
          <div class="cluster">
            <button class="primary" disabled={busy()||measuring()} onClick={()=>playing()?pause():begin()}><Icon name={playing()?"pause":"play"}/>{playing()?"Pause playback":"Play preview"}</button>
            <button disabled={playing()||cursor()===all().length} onClick={step}>Step frame</button>
            <button onClick={restart}>Reset playhead</button>
            <span class="tag">{cursor()} / {all().length} locked</span>
          </div>
          <div class="cluster">
            <select aria-label="Playback speed" value={speed()} onChange={e=>rate(+e.currentTarget.value)}>
              <For each={[.1,.25,.5,1,2]}>{v=><option value={v}>{v}× pace</option>}</For>
            </select>
            <select aria-label="Timeline zoom" value={zoom()} onChange={e=>scale(+e.currentTarget.value)}>
              <For each={[.1,.25,.5,1,2,4]}>{v=><option value={v}>{v} px/ms</option>}</For>
            </select>
          </div>
        </div>
        <div class="time-scroll" ref={tape}>
          <div class="time-grid" style={{width:(span()+116)+"px"}}>
            <div class="time-row"><b>Plan · ms</b><div class="ticks"><For each={Array.from({length:Math.min(80,Math.ceil(span()/95))},(_,i)=>i)}>
              {i=><span style={{left:(14+i*95)+"px"}}>{number(Math.round(start()+i*95/zoom()))}</span>}
            </For></div></div>
            <For each={lanes}>{lane=>
              <div class="time-row"><b>{lane}</b><div class="track">
                <For each={positions().filter(f=>f.row.lane===lane)}>{f=>
                  <button data-index={f.id} data-kind={lane} aria-label={`Event ${f.id+1} ${lane} ${f.row.at_ms} ms`}
                    title={`#${f.id+1} ${lane} · ${f.row.at_ms} ms · ${f.row.length} B`}
                    class="pulse" aria-pressed={target()===f.id} classList={{sent:f.id<cursor()}}
                    style={{left:f.left+"px"}} onClick={()=>anchorAt(f.id)}
                    onPointerDown={e=>{
                      if(f.id<cursor()||!f.row.source||measuring()||busy())return
                      pause();anchorAt(f.id);at=e.clientX;dragIndex=f.id;e.currentTarget.setPointerCapture(e.pointerId)
                    }} onPointerUp={e=>{
                      if(at===undefined||dragIndex!==f.id)return
                      const diff=Math.round((e.clientX-at)/zoom())
                      at=undefined
                      if(Math.abs(diff)>1)delay(Math.max(0,waitBefore()+diff))
                    }} onPointerCancel={()=>{at=undefined}}
                    onKeyDown={e=>{
                      if(!["ArrowLeft","ArrowRight","Home","End"].includes(e.key))return
                      e.preventDefault()
                      const inc=e.key==="ArrowLeft"?-1:1
                      if(e.shiftKey&&f.row.source&&!locked())delay(Math.max(0,waitBefore()+inc*10))
                      else anchorAt(e.key==="End"?all().length-1:e.key==="Home"?0:f.id+inc,true)
                    }}/>
                }</For>
                <Show when={lane==="writes"}><For each={live()?.writes?.samples}>{w=>
                  <span class="write-dot" style={{left:x(w[0]/1000)+"px"}} title={number(w[0])+" µs · "+number(w[1])+" B"}/>
                }</For></Show>
              </div></div>
            }</For>
          </div>
        </div>
        <div class="paneltop">
          <div class="cluster"><button aria-label="Previous region" disabled={page()===0} onClick={()=>anchorAt(page()-48)}><Icon name="left"/></button>
            <small>{page()+1}–{page()+range().length} of {all().length} events</small>
            <button aria-label="Next region" disabled={page()+48>=all().length} onClick={()=>anchorAt(page()+48)}><Icon name="right"/></button></div>
          <div class="entry"><input placeholder="Marker or #" aria-label="Seek marker" value={marker()} onInput={e=>find(e.currentTarget.value)}/>
            <button onClick={()=>jump(marker())}>Seek</button></div>
        </div>
        <Show when={controller().bookmarks.length}><div class="cluster marks"><For each={controller().bookmarks}>{v=>
          <button onClick={()=>jump(v)}>{v}</button>
        }</For></div></Show>
      </div>
      <div class="two">
        <div class="stack">
          <Panel title={`Event ${target()+1} · ${selected().lane}`} tools={<span class="tag">{locked()?"Locked":number(selected().at_ms)+" ms"}</span>}>
            <dl><dt>Stable ID</dt><dd>{selected().id}</dd><dt>Payload range</dt><dd>{selected().start} + {selected().length} B</dd>
              <dt>Buffered</dt><dd>{selected().buffered} B</dd><dt>Body fragments</dt><dd>{number(selected().pieces)}</dd></dl>
            <Show when={selected().length<selected().buffered}><div class="warning">Truncated at byte {selected().start+selected().length}. Preview includes unsent bytes.</div></Show>
            <Show when={packet()}>
              <div class="formgrid"><label>Extra delay in ms<input type="number" min="0" max="45000" value={waitBefore()} disabled={locked()||measuring()} onChange={e=>delay(e.currentTarget.valueAsNumber)}/></label>
                <label>Marker<input value={anchor()} onInput={e=>setMarker(e.currentTarget.value)}/></label></div>
              <div class="cluster"><button onClick={()=>markerFor(anchor())}>Set marker</button>
                <button onClick={bookmark}>{controller().bookmarks.includes(packet()!.id)?"Unbookmark":"Bookmark"}</button></div>
            </Show>
            <Show when={selected().bytes}>
              <textarea class="code-input" aria-label="Native bytes" rows={6} value={draftBytes()} readOnly={locked()||valid()||!packet()||!sse()} onInput={e=>editBytes(e.currentTarget.value)}/>
              <button disabled={locked()||valid()||!packet()||!sse()} onClick={()=>void preview({...controller(),records:controller().records.map(v=>v.id===packet()?.id?{...v,bytes:draftBytes()}:v)})}>Update native event</button>
              <details><summary>First 64 bytes and fragment ends</summary><pre>{selected().hex_preview}{"\n"}{selected().boundaries.join(" · ")}</pre></details>
            </Show>
          </Panel>
          <Panel title="Schedule">
            <fieldset disabled={busy()||measuring()} class="formbody stack">
              <div class="formgrid">
                {numeric("headers_ms","Headers in ms")}{numeric("first_text_ms","First text in ms")}
                {numeric("interval_ms","Interval in ms")}{numeric("burst","Group size")}
                {numeric("heartbeat_ms","Heartbeat in ms")}{numeric("usage_ms","Usage delay in ms")}
                {numeric("jitter_ms","Jitter in ms")}{numeric("seed","Jitter seed")}
                {numeric("slice_bytes","Split every N bytes")}{numeric("close_ms","Close delay in ms")}
              </div>
              <label class="check"><input type="checkbox" checked={scheduled().split_utf8} onChange={e=>set({split_utf8:e.currentTarget.checked})}/>Split the first multibyte character</label>
              <div class="cluster">
                <button disabled={!sse()||!valid()} onClick={()=>void preview({...controller(),mode:"fault"})}>Enable fault mode</button>
                <button disabled={!safe()} onClick={()=>safe()&&void preview(safe()!,true)}>Restore valid plan</button>
              </div>
              <Show when={!valid()&&sse()}>
                <div class="warning">Fault mode · Choose one deliberate disruption at the selected record. Restore the valid plan to clear it.</div>
                <label>Cut length in bytes<input type="number" min="1" value={cut()} onInput={e=>limit(e.currentTarget.valueAsNumber)}/></label>
                <div class="cluster"><For each={effects}>{effect=><button disabled={!packet()||locked()||effect==="partial_arguments"&&packet()?.kind!=="arguments"} onClick={()=>fault(effect)}>{label(effect)}</button>}</For></div>
              </Show>
              <small>Arrow keys move between frames. Drag a record or use Shift and arrows to adjust its delay. Simultaneous ticks spread horizontally for selection. Numeric times are authoritative.</small>
            </fieldset>
          </Panel>
        </div>
        <div class="stack">
          <Panel title="Client reconstruction" tools={<span class="tag">{plan().length} B</span>}>
            <div class="cluster">
              <button class="primary" disabled={busy()||measuring()} onClick={()=>void wire()}>Test over HTTP</button>
              <Show when={measuring()}><button onClick={()=>abort?.abort()}>Cancel transfer</button></Show>
              <button onClick={()=>pin(doc())}>Pin baseline</button>
              <button onClick={()=>void diff()}>Compare traces</button>
            </div>
            <Show when={live()}>{v=><div class="banner" role="status">{v().match?"Exact byte match":"Delivery differs"} · {v().bytes} B · {v().lost?"interrupted":"complete"}</div>}</Show>
            <Show when={comparison()}>{v=><p>{v().same_payload?"Same payload":"Payload differs"} · {v().changed.length} changed events <code class="break">{v().changed.join(" ")}</code></p>}</Show>
            <pre>{pretty(plan().result)}</pre>
            <small>Application SHA-256</small><code class="break">{plan().digest}</code>
          </Panel>
          <Panel title="Observed HTTP writes">
            <p>Time since connection acceptance. Counts include headers and HTTP framing. Socket writes may coalesce planned fragments.</p>
            <select aria-label="Inspect connection" onChange={e=>setPicked(+e.currentTarget.value||undefined)}>
              <option value="0">Latest test transfer</option>
              <For each={p.rows}>{r=><option value={r.id}>#{r.id} · {r.route}</option>}</For>
            </select>
            <Show when={observed()??live()?.writes} fallback={<small>Run an HTTP test or choose a completed request.</small>}>{w=><>
              <dl><dt>Released</dt><dd>{number(w().released_us)} µs</dd>
              <dt>Last write</dt><dd>{number(w().last_us)} µs</dd>
              <dt>Total</dt><dd>{number(w().http_bytes)} B · {number(w().count)} writes</dd></dl>
              <details><summary>First 48 socket writes</summary><pre>{w().samples.map(s=>s[0]+" µs · "+s[1]+" B").join("\n")}</pre></details>
            </>}</Show>
          </Panel>
          <Panel title="Apply scheduling to an active rule">
            <p>Only timing and the selected fault are published. The active rule still supplies its own content. Choose a rule with the required event boundaries.</p>
            <select aria-label="Target rule" onChange={e=>{editRule(e.currentTarget.value);arm(false)}}>
              <option value="">Choose a rule…</option>
              <For each={list(scenario()?.document?.rules)}>{v=><option>{word(obj(v).id)}</option>}</For>
            </select>
            <button disabled={!rule()||!sse()||measuring()} onClick={()=>armed()?void publish():arm(true)}>{armed()?"Confirm schedule":"Review schedule"}</button>
            <Show when={armed()}><pre>{pretty(scheduled())}</pre></Show>
          </Panel>
        </div>
      </div>
    </Show>
  </div>
}
