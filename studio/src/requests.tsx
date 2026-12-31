import {lazy,Suspense,For,Match,Show,Switch,createEffect,createMemo,createResource,createSignal,onCleanup,onMount} from "solid-js"
import {Api,Row,download,duration,failed,label,number,result,route} from "./api"
import {Glyph,Icon} from "./icons"

export function Stats(p:{rows:Row[];total:number}){
  const metrics=createMemo(()=>{
    const all=p.rows
    const ms=all.flatMap(r=>r.elapsed_ms===undefined?[]:[r.elapsed_ms]).sort((a,b)=>a-b)
    return [
      ["Requests",number(p.total),"requests","purple"],
      [p.total>all.length?"Streams in view":"Streams",number(all.filter(r=>r.fields?.stream).length),"stream","teal"],
      [p.total>all.length?"Errors in view":"Errors",number(all.filter(failed).length),"alert","red"],
      ["Median latency",ms.length?(ms[Math.floor(ms.length/2)]===0?"<1 ms":number(ms[Math.floor(ms.length/2)])+" ms"):"—","clock","blue"]
    ] as const
  })
  const bars=createMemo(()=>Array.from({length:32},(_,i)=>p.rows[31-i]))
  return <section class="stats box" aria-label="Traffic overview">
    <For each={metrics()}>{m=><div class={"metric "+m[3]}><div><Icon name={m[2]} size={16}/>{m[0]}</div><strong>{m[1]}</strong></div>}</For>
    <div class="chart"><div class="pair"><span>Recent outcomes</span><span>{Math.min(p.rows.length,32)}</span></div>
      <svg width="100%" viewBox="0 0 192 32" preserveAspectRatio="none" role="img" aria-label="Outcomes, newest on the right">
        <For each={bars()}>{(r,i)=>{
          const height=r?Math.round(9+Math.min(22,Math.log2(1+(r.elapsed_ms??0))*3)):5
          return <rect width="4" x={i()*6} rx="2" y={32-height} height={height} fill={!r?"var(--line)":failed(r)?"var(--danger)":r.fields?.stream?"var(--green)":"var(--accent)"}><title>{r?"#"+r.id+" · "+duration(r):"No request"}</title></rect>
        }}</For>
      </svg>
    </div>
  </section>
}

export function Badge(p:{row:Row}){
  return <span class="badge" classList={{bad:failed(p.row),pending:result(p.row)==="pending"}}><i/>{label(result(p.row))}</span>
}
export function Empty(p:{title:string;icon?:Glyph;body?:string}){
  return <div class="empty"><span class="bubble"><Icon name={p.icon??"requests"} size={25}/></span><strong>{p.title}</strong><Show when={p.body}><p>{p.body}</p></Show></div>
}

function RequestList(p:{rows:Row[];selected?:number;select:(id:number)=>void}){
  const [offset,setOffset]=createSignal(0)
  const height=66
  const [limit,setLimit]=createSignal(14)
  const start=createMemo(()=>Math.min(Math.max(0,Math.floor(offset()/height)-2),Math.max(0,p.rows.length-limit())))
  const slice=createMemo(()=>p.rows.slice(start(),start()+limit()))
  let list!:HTMLDivElement
  onMount(()=>{
    const watch=new ResizeObserver(()=>setLimit(Math.max(12,Math.min(40,5+Math.ceil(list.clientHeight/height)))))
    watch.observe(list)
    onCleanup(()=>watch.disconnect())
  })
  function move(e:KeyboardEvent,index:number){
    const keys=["ArrowDown","ArrowUp","Home","End"]
    if(!keys.includes(e.key))return
    e.preventDefault()
    const target=e.key==="End"?p.rows.length-1:e.key==="Home"?0:Math.max(0,Math.min(p.rows.length-1,index+(e.key==="ArrowDown"?1:-1)))
    list.scrollTop=Math.max(0,target*height-list.clientHeight/2+height/2)
    setOffset(list.scrollTop)
    const r=p.rows[target]
    if(r){p.select(r.id);queueMicrotask(()=>list.querySelector<HTMLButtonElement>(`[data-row="${r.id}"]`)?.focus({preventScroll:true}))}
  }
  return <div class="list" ref={list} role="group" aria-label="Recent requests" onScroll={e=>setOffset(e.currentTarget.scrollTop)}>
    <div style={{height:p.rows.length*height+"px"}}>
      <div style={{"padding-top":start()*height+"px"}}>
        <For each={slice()}>{(row,index)=>
          <button class="item" data-row={row.id} aria-pressed={row.id===p.selected}
            onKeyDown={e=>move(e,start()+index())} onClick={()=>p.select(row.id)}>
            <span class="id">#{row.id}</span>
            <span class="endpoint"><code>{route(row)}</code><small>
              <Icon name={row.fields?.stream?"stream":"json"} size={13}/>{row.fields?.stream?"Stream":"JSON"}
              <span>·</span><span>{row.decision?.winner??row.issue?.code??result(row)}</span>
            </small></span>
            <span class="http" classList={{bad:failed(row)}}>{row.status??"—"}</span>
            <span class="time">{duration(row)}</span>
          </button>
        }</For>
      </div>
    </div>
  </div>
}
function Transfer(p:{r:Row}){
  return <Show when={p.r.progress}>{g=><div class="section">
    <h3>Generated output</h3>
    <dl><dt>Decoded bytes</dt><dd>{number(g().bytes)}</dd>
    <dt>HTTP body bytes</dt><dd>{number(g().wire_body_bytes)}</dd>
    <dt>Loop steps</dt><dd>{number(g().steps)}</dd>
    <dt>Estimated tokens</dt><dd>{number(g().approx_tokens)}</dd></dl>
    <p>{g().complete?"Final SHA-256":"Prefix SHA-256"}</p>
    <code class="break">{g().sha256}</code>
  </div>}</Show>
}
function RequestData(p:{api:Api;r:Row}){
  const [text,setText]=createSignal<{role:string;text:string}[]>()
  const [notice,setNotice]=createSignal("")
  let expiry=0
  onCleanup(()=>clearTimeout(expiry))
  const reveal=async()=>{
    try{
      const reply=await p.api.post<{messages:{role:string;text:string}[];remaining_ms:number}>("captures",{action:"read",id:p.r.id})
      clearTimeout(expiry)
      expiry=window.setTimeout(()=>setText(undefined),Math.max(1,reply.remaining_ms))
      setText(reply.messages)
    }catch{setNotice("The opted-in sample is no longer available.")}
  }
  return <>
    <Show when={p.r.captured}>
      <div class="section">
        <button onClick={()=>text()?setText(undefined):void reveal()}><Icon name="eye"/>{text()?"Hide":"Show"} synthetic text</button>
        <p>{notice()}</p>
        <For each={text()}>{m=><div><h3>{m.role}</h3><pre>{m.text}</pre></div>}</For>
      </div>
    </Show>
    <div class="section"><h3>Raw field shapes</h3><pre>{JSON.stringify(p.r.details?.request?.shape??p.r.fields?.source??{},null,2)}</pre></div>
    <div class="section"><h3>Normalized request</h3><pre>{JSON.stringify(p.r.fields??p.r.issue,null,2)}</pre></div>
  </>
}
function Decision(p:{r:Row}){
  return <div class="section"><h3>Rule evaluation</h3>
    <Show when={p.r.decision?.draw}>{d=><dl>
      <dt>Outcome</dt><dd>{d().chosen}</dd>
      <dt>Source</dt><dd>{d().source} · #{d().ordinal}</dd>
      <dt>Added delay</dt><dd>{d().delay_ms} ms</dd>
    </dl>}</Show>
    <For each={p.r.decision?.candidates} fallback={<p>No conditions were evaluated.</p>}>{c=><details class="line">
      <summary><b>{c.id}</b> · {label(c.failed_field??c.result)}</summary>
      <pre>{JSON.stringify(c.checks??[],null,2)}</pre>
    </details>}</For>
  </div>
}
function Events(p:{r:Row}){
  return <div class="section">
    <h3>Response timeline</h3>
    <Show when={p.r.details?.timeline} fallback={<p>No stream schedule for this response.</p>}>{t=><>
      <p>Scheduled from the first body poll. {number(p.r.frames)} records produced.</p>
      <ol class="steps">
        <li><span>Headers</span><code>+{t().headers_ms} ms</code></li>
        <For each={t().steps}>{v=><li><span>{label(v.event)}</span><code>{v.at_ms} ms</code></li>}</For>
      </ol>
      <Show when={t().count>t().steps?.length}><p>Showing the first {t().steps.length} of {number(t().count)} scheduled events.</p></Show>
    </>}</Show>
    <Show when={p.r.details?.writes}>{w=><div class="line">
      <h3>HTTP socket observations</h3>
      <dl><dt>Headers released</dt><dd>{number(w().released_us)} µs</dd>
      <dt>Last write</dt><dd>{number(w().last_us)} µs</dd>
      <dt>HTTP bytes accepted</dt><dd>{number(w().http_bytes)} B</dd>
      <dt>Socket writes</dt><dd>{number(w().count)}</dd></dl>
    </div>}</Show>
    <div class="line pair"><Badge row={p.r}/><span>{duration(p.r)}</span></div>
  </div>
}
function Summary(p:{r:Row}){
  const request=()=>p.r.details?.request
  return <>
    <div class="section">
      <div class="url"><span>{p.r.method??"POST"}</span><code>{route(p.r)}</code></div>
      <Show when={p.r.issue||p.r.decision?.reason}><p class="warning">{p.r.issue?.code??p.r.decision?.reason} {p.r.issue?.path}</p></Show>
      <dl>
        <dt>HTTP status</dt><dd class="pilltext" classList={{bad:failed(p.r)}}>{p.r.status??"—"}</dd>
        <dt>Delivery</dt><dd>{p.r.fields?.stream?"Event stream":"JSON"}</dd>
        <dt>Elapsed</dt><dd>{duration(p.r)}</dd>
        <dt>Request size</dt><dd>{number(p.r.request_bytes)} B</dd>
        <dt>Test key</dt><dd>#{p.r.key_id??"—"}</dd>
        <dt>Messages</dt><dd>{number(p.r.fields?.message_count)}</dd>
        <Show when={p.r.fields?.stream}><dt>Stream records</dt><dd>{number(p.r.frames)}</dd></Show>
      </dl>
    </div>
    <Show when={p.r.decision?.winner}><div class="section">
      <h3>Matched rule</h3>
      <div class="winner"><span><Icon name="scenarios"/>{p.r.decision?.winner}</span>
        <small>rev {p.r.decision?.revision??"—"}</small>
      </div>
    </div></Show>
    <Transfer r={p.r}/>
    <Show when={p.r.details?.transition}>{t=><div class="section"><h3>Conversation state</h3>
      <div class="cluster"><code>{t().before}</code><Icon name="arrow"/><code>{t().after}</code></div>
      <p>Turn {t().turn} · revision {t().version} · {t().unknown?"unknown delivery":t().waiting?"awaiting a result":"settled"}</p>
    </div>}</Show>
    <Show when={request()?.fault}>{v=><div class="section"><h3>Injected fault</h3><p>{v().id} · {label(v().kind)}</p><code>{v().request_id}</code></div>}</Show>
    <div class="section">
      <h3>Usage and work</h3>
      <dl><dt>Work</dt><dd>{request()?.work??"request"} · attempt {request()?.attempt??1}</dd>
      <dt>Fixture input / output</dt><dd>{request()?.usage?.join(" / ")??"Unspecified"}</dd>
      <dt>Offered tools</dt><dd>{number(p.r.fields?.tools)}</dd></dl>
    </div>
  </>
}
function Detail(p:{api:Api;row:Row;sample:boolean;finished?:string}){
  const [tab,setTab]=createSignal("Summary")
  const [details]=createResource(()=>p.row.id+"-"+p.row.stamp,()=>p.sample?Promise.resolve(p.row):p.api.read<Row>("requests/"+p.row.id).catch(error=>{if(p.finished)return p.row;throw error}))
  const current=()=>details.error||details()?.id!==p.row.id?undefined:details()
  return <section class="detail box" aria-label="Request details">
    <div class="paneltop"><h2>Request #{p.row.id}</h2><Badge row={p.row}/></div>
    <div class="tabs"><For each={["Summary","Input","Decision","Timeline"]}>{name=>
      <button aria-pressed={tab()===name} onClick={()=>setTab(name)}>{name}</button>
    }</For></div>
    <div class="detail-scroll">
      <Show when={current()} keyed fallback={<p class="inset">{details.error?"Request expired. Select a newer entry.":"Loading details…"}</p>}>{r=>
        <Switch fallback={<Summary r={r}/>}>
          <Match when={tab()==="Input"}><RequestData r={r} api={p.api}/></Match>
          <Match when={tab()==="Decision"}><Decision r={r}/></Match>
          <Match when={tab()==="Timeline"}><Events r={r}/></Match>
        </Switch>
      }</Show>
    </div>
  </section>
}

const Trial=lazy(()=>import("./trial"))
export function Requests(p:{go:(to:import("./sections").Section)=>void;demo:boolean;api:Api;rows:Row[];total:number;role:string;finished?:string;paused:boolean;toggle:()=>void;disconnected:boolean;compact:boolean}){
  const [selected,setSelected]=createSignal<number>()
  const [testing,setTesting]=createSignal<boolean>()
  const canTry=()=>p.role==="owner"&&!p.finished&&!p.compact
  const trial=()=>canTry()&&(testing()??p.total===0)
  function startTrial(){
    setTesting(true)
    setQuery("")
    setFilter("All")
    setSelected(undefined)
    if(p.paused)p.toggle()
  }
  const [filter,setFilter]=createSignal("All")
  const [query,setQuery]=createSignal("")
  const [searchText,setSearchText]=createSignal(false)
  const [captured]=createResource(()=>searchText()&&query().trim()?query().trim():false,
    text=>p.api.post<{ids:number[]}>("captures",{action:"search",text}))
  const visible=createMemo(()=>p.rows.filter(r=>{
    const q=query().toLowerCase().trim()
    if(q&&!`#${r.id} ${route(r)} ${r.status} ${r.decision?.winner??""} ${result(r)}`.toLowerCase().includes(q)
      &&(captured.error||!captured()?.ids.includes(r.id)))return false
    return filter()==="All"||(filter()==="Errors"?failed(r):r.fields?.stream)
  }))
  const active=createMemo(()=>visible().find(r=>r.id===selected())??visible()[0])
  let search!:HTMLInputElement
  const keys=(e:KeyboardEvent)=>{
    if(e.key==="/"&&!(e.target instanceof HTMLInputElement)&&!(e.target instanceof HTMLTextAreaElement)){
      e.preventDefault();search.focus()
    }
  }
  onMount(()=>document.addEventListener("keydown",keys))
  onCleanup(()=>document.removeEventListener("keydown",keys))
  createEffect(()=>{if(!active())setSelected(undefined)})
  return <>
    <div class="titlebar">
      <div class="cluster"><h1>Requests</h1>
        <span class="badge" classList={{pending:p.paused||p.role==="sample",bad:p.disconnected}}>
          <i/>{p.finished?label(p.finished):p.role==="sample"?"Sample":p.paused?"Paused":p.disconnected?"Reconnecting":"Live"}</span>
      </div>
      <div class="cluster">
        <Show when={canTry()&&!trial()}>
          <button class="primary" onClick={startTrial}><Icon name="play" size={15}/>Try a request</button>
        </Show>
        <Show when={p.role!=="sample"&&!p.finished}>
          <button onClick={p.toggle} title="Pause display only"><Icon name={p.paused?"play":"pause"} size={15}/>{p.paused?"Resume":"Pause"}</button>
        </Show>
        <button onClick={()=>download("requests.json",{schema:"antigem.summary/v1",records:visible().map(r=>({id:r.id,route:route(r),http:r.status,result:result(r),frames:r.frames,elapsed_ms:r.elapsed_ms}))})}><Icon name="download" size={15}/>Export</button>
      </div>
    </div>
    <Show when={trial()}>
      <Suspense fallback={<p>Loading local models…</p>}>
        <Trial api={p.api} demo={p.demo} go={p.go} start={startTrial} close={()=>setTesting(false)}/>
      </Suspense>
    </Show>
    <Show when={!p.compact}><Stats rows={p.rows} total={p.total}/></Show>
    <div class="traffic">
      <section class="box history">
        <div class="paneltop"><div class="cluster"><h2>Traffic</h2><span class="count">{visible().length}</span></div>
          <div class="chips"><For each={["All","Streams","Errors"]}>{name=>
            <button aria-pressed={filter()===name} onClick={()=>{setSelected(undefined);setFilter(name)}}>{name}</button>
          }</For></div>
        </div>
        <label class="search"><Icon name="search" size={16}/><input type="search" ref={search} maxLength={128} aria-label="Search requests" placeholder="Search by route, rule or status" value={query()} onInput={e=>setQuery(e.currentTarget.value)}/><kbd>/</kbd></label>
        <Show when={p.role==="owner"&&query()}><label class="opt"><input type="checkbox" checked={searchText()} onChange={e=>setSearchText(e.currentTarget.checked)}/> Search opted-in synthetic messages</label></Show>
        <div class="columns"><span>ID</span><span>Endpoint</span><span>HTTP</span><span>Time</span></div>
        <Show when={visible().length} fallback={<Empty title={p.rows.length?"No matches":"Waiting for requests"} body={p.rows.length?"Try another search or filter.":"Send a message above or connect your app from Providers."}/>}>
          <RequestList rows={visible()} selected={active()?.id} select={setSelected}/>
        </Show>
        <div class="footnote pair"><span>Latest {Math.min(p.total,64)} of {number(p.total)}</span>
          <Show when={selected()!==undefined} fallback={<span>{p.finished?"End of run":"Following latest"}</span>}><button class="bare" onClick={()=>setSelected(undefined)}>Follow latest</button></Show>
        </div>
      </section>
      <Show when={active()} fallback={<div class="box"><Empty icon="grid" title="No request selected" body="Inspect the input, matched rule and delivery timeline."/></div>}>{r=>
        <Detail row={r()} api={p.api} sample={p.role==="sample"} finished={p.finished}/>
      }</Show>
    </div>
  </>
}
