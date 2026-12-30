import {For,Show,createMemo,createResource,createSignal} from "solid-js"
import {Context,Panel} from "./sections"
import {download,errorText,every,number} from "./api"
import {pretty} from "./doc"
import {Icon} from "./icons"

type Key={run:string;key_id:number}
type Info={id:string;revision:number;entries:number;quota_bytes:number;bytes:number;receipts:number;snapshots:string[]}
type Mode={readable:boolean;writable:boolean;available:boolean}
type Node={path:string;kind:string;bytes:number;digest:string;revision:number;mode:Mode}
type Read=Node&{project_revision:number;text?:string;handle?:string;octets?:number[]}
type Git={work:string;index:string;changes:{path:string;work:string;index:string}[]}
type View=Info&{files:Node[];commands:string[];git:Git}
type Report={command:string;kind:string;project_revision:number;output:{exit:number;stdout:string;stderr:string}}
type Snapshot={content:{kind:string;text?:string};mode:Mode}
type TreeDiff={work:string;index:string;changes:{path:string;before?:Snapshot;after?:Snapshot}[]}
type Index={projects:{key:Key;info:Info}[]}
type Draft={key:Key;view:View;node?:Node;read?:Read;text:string}
const token=(key:Key)=>key.key_id+"/"+key.run
const saved="virtual-edit"

export default function Projects(p:Context){
  const [index,{refetch}]=createResource(()=>p.api.read<Index>("projects"))
  const [keys]=createResource(()=>p.api.get("keys"))
  const [session,set]=createSignal<Draft|undefined>(p.api.drafts.get(saved) as Draft|undefined)
  const [source,setSource]=createSignal("")
  const [creating,newProject]=createSignal(false)
  const [id,setKey]=createSignal(0)
  const [run,setRun]=createSignal("demo")
  const [command,ran]=createSignal<Report>()
  const [busy,wait]=createSignal(false)
  const [error,warn]=createSignal("")
  const [notice,say]=createSignal("")
  const [path,setPath]=createSignal("")
  const [name,setName]=createSignal("before")
  const [snapshot,restore]=createSignal("initial")
  const [action,arm]=createSignal("")
  const [filter,search]=createSignal("")
  const current=()=>session()?.node
  const changed=()=>!!session()?.read&&session()?.read?.text!==undefined&&session()?.text!==session()?.read?.text
  const stale=createMemo(()=>{
    const d=session(),i=index()
    return d&&i&&d.view.revision!==i.projects.find(x=>token(x.key)===token(d.key))?.info.revision
  })
  const apply=<T,>(key:Key,request:object)=>p.api.post<T>("projects",{action:"apply",key,request})
  every(2500,()=>{void refetch()})
  function remember(value?:Draft){
    if(value)p.api.drafts.set(saved,value);else p.api.drafts.delete(saved)
    set(value)
  }
  async function perform(fn:()=>Promise<void>){
    if(busy())return
    wait(true);warn("");say("")
    try{await fn()}catch(e){warn(errorText(e))}
    finally{wait(false);void refetch()}
  }
  async function open(key:Key,selected?:string){
    const view=await apply<View>(key,{op:"view"})
    const node=view.files.find(n=>n.path===selected)
    let read:Read|undefined
    if(node&&node.kind!=="directory"&&node.mode.readable&&node.mode.available){
      read=await apply<Read>(key,{op:"read",path:node.path})
      if(read.project_revision!==view.revision){
        warn("The project changed during the read. Reload and try again.")
        return
      }
    }
    remember({key,view,node,read,text:read?.text??""})
    ran(undefined);arm("");setPath("")
    if(!view.snapshots.includes(snapshot()))restore("initial")
  }
  async function start(){
    try{JSON.parse(source())}catch{warn("Fix the fixture JSON before opening it.");return}
    const key={key_id:id(),run:run()}
    await p.api.post("projects",'{"action":"open","key":'+JSON.stringify(key)+',"fixture":'+source()+'}')
    await open(key);newProject(false);setSource("");say("Virtual project ready.")
  }
  async function change(d:Draft,op:object,next=d.node?.path){
    const receipt=await apply<{revision:number}>(d.key,{op:"edit",id:"edit-"+crypto.randomUUID(),expected:d.view.revision,change:op})
    await open(d.key,next)
    say("Saved revision "+receipt.revision+".")
  }
  const projectKeys=()=>keys()?.keys.filter(k=>!k.provider&&(!k.scopes||k.scopes.includes("tools")))??[]
  async function example(){
    setSource(pretty(await p.api.post("projects",{action:"example"})))
    setKey(projectKeys()[0]?.id??0)
    newProject(true)
  }
  async function prepareJob(d:Draft){
    const diff=await apply<TreeDiff>(d.key,{op:"export"})
    if(diff.work!==d.view.git.work||diff.index!==d.view.git.index){warn("The diff changed. Reload the tree first.");return}
    const file=diff.changes.find(change=>change.path===d.node?.path)
    const ready=(content?:Snapshot)=>content?.mode.available&&content.mode.readable&&content.mode.writable&&content.content.kind==="text"
    const old=file?.before?.content.text,updated=file?.after?.content.text
    if(!file||!ready(file.before)||!ready(file.after)||old===undefined||updated===undefined||old===updated||
       file.path.length>160||file.path.split("/").length>4||file.path.split("/").some(k=>!/^[a-z0-9_-][a-z0-9_.-]{0,47}$/i.test(k))||
       [old,updated].some(text=>new TextEncoder().encode(text).length>16384)){
      warn("Select one changed, writable text file with a simple relative path and up to 16 KiB per version")
      return
    }
    const path=file.path
    download("review-job.json",{schema:"antigem.workspace/v1",id:"studio",actor:"developer",files:{[path]:old},steps:[
      {id:"apply",action:"replace",path,expected:1,text:updated},
      {id:"check",action:"assert_text",path,expected:2,text:updated},
      {id:"restore",action:"restore",path,expected:2}]})
    say("Job exported for CLI review. Studio remains virtual.")
  }
  async function discard(d:Draft){
    await p.api.post("projects",{action:"discard",key:d.key,expected:d.view.revision})
    remember();arm("");say("Project discarded. Start a new run to reuse the same fixture.")
  }
  return <div class="stack">
    <div class="pair">
      <div class="cluster"><span class="badge">In memory</span><small>No host files or shell processes</small></div>
      <div class="cluster">
        <select class="narrow" aria-label="Virtual project" disabled={busy()||changed()||creating()} value={session()?token(session()!.key):""} onChange={e=>{
          const project=index()?.projects.find(v=>token(v.key)===e.currentTarget.value)
          if(project)void perform(()=>open(project.key))
        }}><option value="" disabled>Select a run</option>
          <For each={index()?.projects}>{v=><option value={token(v.key)}>Key #{v.key.key_id} · {v.key.run}</option>}</For>
        </select>
        <button class="primary" disabled={busy()||creating()||changed()||!projectKeys().length} onClick={()=>void perform(example)}><Icon name="plus"/>New fixture</button>
      </div>
    </div>
    <Show when={error()}><p class="warning" role="alert">{error()}. Your local edit is still available.</p></Show>
    <Show when={notice()}><small role="status">{notice()}</small></Show>
    <Show when={creating()}>
      <Panel title="Create an isolated tree">
        <div class="formgrid">
          <label>Test key<select value={id()} onChange={e=>setKey(Number(e.currentTarget.value))}>
            <For each={projectKeys()}>{k=><option value={k.id}>#{k.id} · {k.label??"Test key"}</option>}</For>
          </select></label>
          <label>Run name<input value={run()} onInput={e=>setRun(e.currentTarget.value)}/></label>
        </div>
        <label>Project fixture<textarea class="code-input" spellcheck={false} rows={14} value={source()} onInput={e=>setSource(e.currentTarget.value)}/></label>
        <div class="cluster"><button disabled={busy()||!id()} class="primary" onClick={()=>void perform(start)}>Create virtual project</button>
          <button disabled={busy()} onClick={()=>{newProject(false);setSource("")}}>Cancel</button></div>
      </Panel>
    </Show>
    <Show when={!creating()&&!session()}>
      <Panel title="Try a coding task">
        <p>Choose <b>New fixture</b> for a price helper with a subtraction bug. Edit the tree with a client or by hand. Stage the fix and run a simulated check before restoring the initial state.</p>
        <Show when={keys()&&!projectKeys().length}><button onClick={()=>p.go("Test keys")}>Create a key with tools scope</button></Show>
      </Panel>
    </Show>
    <Show when={!creating()&&session()}>{d=><>
      <div class="pair">
        <div><b>{d().view.id} · r{d().view.revision}</b> · {d().view.entries} entries · {number(d().view.bytes)} / {number(d().view.quota_bytes)} bytes</div>
        <div class="cluster">
          <button disabled={busy()} onClick={()=>void perform(()=>open(d().key,current()?.path))}>{changed()?"Discard edit and reload":"Reload tree"}</button>
          <button disabled={busy()} onClick={()=>{
            if(changed()&&action()!=="close"){arm("close");return}
            remember();arm("");ran(undefined);warn("");say("")
          }}>{action()==="close"?"Confirm close and discard edit":"Close view"}</button>
          <button disabled={busy()||!!stale()||changed()} onClick={()=>void perform(async()=>{
            const diff=await apply<{work:string;index:string}>(d().key,{op:"export"})
            if(diff.work!==d().view.git.work||diff.index!==d().view.git.index){warn("The diff changed. Reload the tree first.");return}
            download("virtual-diff.json",diff)
          })}><Icon name="download"/>Export diff</button>
        </div>
      </div>
      <Show when={stale()}><div class="warning">The project changed elsewhere. Your draft is preserved. Copy your changes before reloading.</div></Show>
      <div class="split">
        <div class="stack">
          <Panel title="Files">
            <input type="search" aria-label="Filter paths" placeholder="Filter paths" value={filter()} onInput={e=>search(e.currentTarget.value)}/>
            <div class="choices">
              <For each={d().view.files.filter(n=>n.path.includes(filter()))}>{n=>
                <button class="choice" disabled={busy()||changed()} aria-pressed={current()?.path===n.path} onClick={()=>void perform(()=>open(d().key,n.path))}>
                  <Icon name={n.kind==="directory"?"project":"files"}/>
                  <span><b>{n.path}</b><small>{n.mode.available?n.mode.writable?n.kind:"read only":"unavailable"} · {number(n.bytes)} B</small></span>
                  <small>r{n.revision}</small>
                </button>}
              </For>
            </div>
            <div class="cluster">
              <input aria-label="New path" placeholder="src/helper.ts" value={path()} onInput={e=>setPath(e.currentTarget.value)}/>
              <button disabled={!path()||busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"create",path:path(),content:{kind:"text",text:""}},path()))}>New file</button>
              <button disabled={!path()||busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"create",path:path(),content:{kind:"directory"}},path()))}>New directory</button>
            </div>
          </Panel>
          <Panel title="Snapshots">
            <div class="cluster">
              <input aria-label="Snapshot name" value={name()} onInput={e=>setName(e.currentTarget.value)}/>
              <button disabled={busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"snapshot",name:name()}))}>Save snapshot</button>
            </div>
            <div class="cluster">
              <select aria-label="Restore point" value={snapshot()} onChange={e=>{arm("");restore(e.currentTarget.value)}}>
                <option value="initial">initial</option>
                <For each={d().view.snapshots}>{s=><option value={s}>{s}</option>}</For>
              </select>
              <button disabled={busy()||changed()} onClick={()=>action()==="restore"?void perform(()=>change(d(),{kind:"restore",name:snapshot()})):arm("restore")}>
                {action()==="restore"?"Confirm restore":"Restore snapshot"}
              </button>
              <button disabled={busy()||changed()} onClick={()=>action()==="discard"?void perform(()=>discard(d())):arm("discard")}>
                {action()==="discard"?"Confirm discard":"Discard project"}
              </button>
            </div>
          </Panel>
        </div>
        <div class="stack">
          <Show when={current()} fallback={<Panel title="Choose a file"><p>Open a path to inspect an entry or edit a text file. Simulated tests use only saved content.</p></Panel>}>{node=>
            <Panel title={node().path} tools={<small>r{node().revision}</small>}>
              <Show when={d().read?.text!==undefined}>
                <label>Virtual file contents<textarea class="code-input" rows={8} spellcheck={false} value={d().text} readOnly={busy()||!node().mode.writable}
                  onInput={e=>remember({...d(),text:e.currentTarget.value})}/></label>
                <button class="primary" disabled={busy()||!changed()} onClick={()=>void perform(()=>change(d(),{
                  kind:"replace",path:node().path,before:node().digest,content:{kind:"text",text:d().text}
                }))}>Save virtual file</button>
              </Show>
              <Show when={d().read?.handle}><small>Binary handle · {d().read?.handle}</small>
                <code class="break">{d().read?.octets?.slice(0,64).map(v=>v.toString(16).padStart(2,"0")).join(" ")}</code></Show>
              <Show when={d().read?.text!==undefined}>
                <details><summary>Disposable file test</summary>
                  <p>Studio only edits virtual files. Export this text change to review a separate Linux job that checks the bytes and restores a temporary copy. Only use invented data.</p>
                  <button disabled={busy()||changed()||!!stale()} onClick={()=>void perform(()=>prepareJob(d()))}>Export review job</button>
                  <p>Use <code>antigem-mock workspace preview review-job.json</code> with the optional effects build. A failed isolation probe keeps the run virtual.</p>
                </details>
              </Show>
              <details><summary>File details and permissions</summary>
                <div class="stack tight">
                  <code class="break">{node().digest}</code>
                  <div class="cluster">
                    <For each={["available","readable","writable"] as const}>{k=>
                      <button aria-pressed={node().mode[k]} disabled={busy()||changed()} onClick={()=>void perform(()=>change(d(),{
                        kind:"permissions",path:node().path,before:node().digest,mode:{...node().mode,[k]:!node().mode[k]}
                      }))}>{k} · {node().mode[k]?"on":"off"}</button>}
                    </For>
                  </div>
                  <label>Destination path<input value={path()} onInput={e=>setPath(e.currentTarget.value)}/></label>
                  <div class="cluster">
                    <button disabled={!path()||busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"rename",path:node().path,to:path(),before:node().digest},path()))}>Move entry</button>
                    <button disabled={busy()||changed()} onClick={()=>action()==="remove"?void perform(()=>change(d(),{kind:"remove",path:node().path,before:node().digest},"")):arm("remove")}>
                      {action()==="remove"?"Confirm removal":"Remove entry"}
                    </button>
                  </div>
                </div>
              </details>
            </Panel>
          }</Show>
          <Panel title="Simulated checks" tools={<span class="badge">Fixtures</span>}>
            <div class="cluster"><For each={d().view.commands}>{name=><button disabled={busy()||changed()} onClick={()=>void perform(async()=>{
              ran(await apply<Report>(d().key,{op:"command",name}))
            })}><Icon name="play"/>{name}</button>}</For></div>
            <Show when={command()}>{r=><div class="run">
              <div class="pair"><b>Simulated {r().kind} · r{r().project_revision}</b><span class="badge" classList={{bad:r().output.exit!==0}}>Exit {r().output.exit}</span></div>
              <pre>{r().output.stdout||r().output.stderr}</pre><small>No process started.</small>
            </div>}</Show>
          </Panel>
          <Panel title="Simulated Git">
            <For each={d().view.git.changes} fallback={<p>Working tree clean</p>}>{v=>
              <div class="line"><b class="break">{v.path}</b><p>Index {v.index} · Worktree {v.work}</p></div>}
            </For>
            <div class="cluster">
              <button disabled={busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"stage_all",before:d().view.git.work}))}>Stage all</button>
              <button disabled={busy()||changed()} onClick={()=>void perform(()=>change(d(),{kind:"unstage"}))}>Unstage</button>
            </div>
          </Panel>
        </div>
      </div>
    </>}</Show>
  </div>
}
