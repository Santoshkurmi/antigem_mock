import {For,Index,Show,Switch,Match,createSignal} from "solid-js"
import {Icon} from "./icons"
import {methods,sampleFor,type Profile,type Dict,type Review} from "./service-types"

type Pair=[string,string]
type Part={name:string;filename?:string;media?:string;value?:string;base64?:string}
type Fields="path"|"query"|"variables"|"headers"|"cookies"|"fields"
export type Draft={
  url:string;method:string;protocol:string;keep:boolean;timeout_ms:number;key_id?:number
  path:Pair[];query:Pair[];variables:Pair[];headers:Pair[];cookies:Pair[];fields:Pair[]
  auth:string;user:string;secret:string;kind:string;media:string;data:string;parts:Part[]
}
export const blank=(ws=false):Draft=>({
  url:ws?"/services/v1/updates/events":"/services/v1/inventory/items/{id}",method:"GET",protocol:"shop-v1",keep:false,timeout_ms:5000,
  path:ws?[]:[["id","p2"]],query:ws?[]:[["region","north"]],variables:[],headers:[],cookies:[],fields:[],
  auth:"none",user:"",secret:"",kind:"empty",media:"application/octet-stream",data:"",parts:[]
})
export function presets(profiles:Profile[],socket:boolean,generated?:Review["generated_routes"]){
  const list:Draft[]=[]
  for(const service of profiles){
    const base="/services/v1/"+service.id
    if(socket&&service.kind==="socket"&&service.config){
      list.push({...blank(true),protocol:String(service.config.protocol),url:base+service.config.path})
    }
    if(socket||service.kind!=="http")continue
    for(const entry of service.document?.routes??[]){
      const demo=sampleFor(service,entry)
      const [path,q]=String(demo.target).split("?")
      const item=blank()
      item.method=entry.method
      item.url=entry.id==="orders"?path!:base+entry.path
      item.path=Array.from(item.url.matchAll(/\{([^}]+)\}/g),v=>[v[1]!.split(":")[0]!,entry.id==="lookup"?"p2":"1"])
      item.url=item.url.replace(/\{([^:}]+):[^}]+\}/g,"{$1}")
      item.query=Array.from(new URLSearchParams(q))
      item.headers=demo.headers as Pair[]??[]
      if(demo.body){item.kind="json";item.data=JSON.stringify(demo.body,null,2)}
      if(demo.raw){item.kind="form";item.fields=Array.from(new URLSearchParams(String(demo.raw)))}
      if(demo.fixture)item.kind="multipart"
      list.push(item)
    }
    for(const route of generated?.[service.id]??[]){
      const canWrite=["POST","PUT","PATCH"].includes(route.method)
      list.push({...blank(),url:base+route.path,method:route.method,path:route.path.includes("{id}")?[["id",""]]:[],query:[],
        kind:canWrite?"json":"empty",data:canWrite?"{}":""})
    }
  }
  return list
}
function names(rows:Pair[]){
  const result=Object.fromEntries(rows)
  if(Object.keys(result).length!==rows.length)throw new Error("Only one value is allowed per path parameter or variable.")
  return result
}
export function resolveDraft(d:Draft,ws:boolean){
  const auth=d.auth==="none"?{kind:"none"}:d.auth==="basic"?{kind:"basic",username:d.user,password:d.secret}:{kind:d.auth,value:d.secret}
  const request:Dict={url:d.url,method:ws?"GET":d.method,timeout_ms:d.timeout_ms,key_id:d.key_id,keep:d.keep,
    query:d.query,path:names(d.path),headers:d.headers,cookies:d.cookies,variables:names(d.variables),auth}
  if(!ws&&d.kind!=="empty"){
    const kind=d.kind
    switch(kind){
      case "json":request.body={kind,value:JSON.parse(d.data)};break
      case "text":request.body={kind,value:d.data};break
      case "raw":request.body={kind,media:d.media,value:d.data};break
      case "binary":request.body={kind,media:d.media,base64:d.data};break
      case "form":request.body={kind,fields:d.fields};break
      case "multipart":request.body={kind,parts:d.parts};break
    }
  }
  return ws?{request,protocol:d.protocol}:{request}
}
type Edit={target?:boolean;draft:Draft;set:(update:Partial<Draft>)=>void;socket:boolean;issue:(text:string)=>void}
function Pairs(p:Edit&{field:Fields;title:string;example:string}){
  const rows=()=>p.draft[p.field]
  function change(index:number,k:number,text:string){
    const next=[...rows()]
    const row:Pair=[...next[index]!]
    row[k]=text
    next[index]=row
    p.set({[p.field]:next})
  }
  return <div class="stack">
    <div class="pair"><b>{p.title}</b><button class="bare" onClick={()=>p.set({[p.field]:[...rows(),["",""]]})}><Icon name="plus"/>Add {p.title.toLowerCase()}</button></div>
    <Index each={rows()} fallback={<small>{p.example}</small>}>{(row,i)=><div class="client-pair">
      <input aria-label={p.title+" name "+(i+1)} placeholder="Name" value={row()[0]} onInput={e=>change(i,0,e.currentTarget.value)}/>
      <input aria-label={p.title+" value "+(i+1)} placeholder="Value" value={row()[1]} autocomplete="off" type={p.field==="cookies"?"password":"text"} onInput={e=>change(i,1,e.currentTarget.value)}/>
      <button class="icon bare" aria-label={"Remove "+p.title+" "+(i+1)} onClick={()=>p.set({[p.field]:rows().filter((_,j)=>i!==j)})}><Icon name="close"/></button>
    </div>}</Index>
  </div>
}
async function asBytes(file:File){
  if(file.size>262144)throw new Error("Choose a file up to 256 KiB.")
  const bytes=new Uint8Array(await file.arrayBuffer())
  let wire=""
  for(const b of bytes)wire+=String.fromCharCode(b)
  return btoa(wire)
}
function FileField(p:{name:string;receive:(content:string,file:File)=>void;issue:(text:string)=>void}){
  return <input aria-label={p.name} type="file" onChange={e=>{
    const file=e.currentTarget.files?.[0]
    if(file)void asBytes(file).then(data=>p.receive(data,file)).catch(e=>p.issue(e.message))
  }}/>
}
function Body(p:Edit){
  function part(index:number,value:Partial<Part>){
    p.set({parts:p.draft.parts.map((v,i)=>i===index?{...v,...value}:v)})
  }
  return <>
    <label>Body type<select value={p.draft.kind} onChange={e=>p.set({kind:e.currentTarget.value,data:e.currentTarget.value==="json"?"{}":""})}>
      <option value="empty">None</option><option value="json">JSON</option><option value="text">Text</option>
      <option value="form">URL-encoded form</option><option value="multipart">Multipart form</option>
      <option value="binary">Binary</option><option value="raw">Raw with media type</option>
    </select></label>
    <Show when={["raw","binary"].includes(p.draft.kind)}><label>Media type<input value={p.draft.media} onInput={e=>p.set({media:e.currentTarget.value})}/></label></Show>
    <Switch>
      <Match when={p.draft.kind==="empty"}><small>Choose a body for POST, PUT, PATCH or DELETE.</small></Match>
      <Match when={p.draft.kind==="form"}><Pairs {...p} field="fields" title="Form field" example="Repeat a name to send more than one value."/></Match>
      <Match when={p.draft.kind==="multipart"}>
        <Index each={p.draft.parts}>{(v,i)=><div class="stack svc-base">
          <div class="client-pair">
            <input aria-label={"Part name "+(i+1)} placeholder="Field name" value={v().name} onInput={e=>part(i,{name:e.currentTarget.value})}/>
            <Show when={v().base64!==undefined} fallback={<input aria-label={"Part value "+(i+1)} placeholder="Value" value={v().value} onInput={e=>part(i,{value:e.currentTarget.value})}/>}>
              <input aria-label={"Filename "+(i+1)} value={v().filename} onInput={e=>part(i,{filename:e.currentTarget.value})}/>
            </Show>
            <button class="icon bare" aria-label={"Remove part "+(i+1)} onClick={()=>p.set({parts:p.draft.parts.filter((_,j)=>i!==j)})}><Icon name="close"/></button>
          </div>
          <Show when={v().base64!==undefined}>
            <FileField issue={p.issue} name={"Attachment "+(i+1)} receive={(base64,file)=>part(i,{base64,filename:file.name,media:file.type||"application/octet-stream"})}/>
            <label>Part media type<input value={v().media??""} onInput={e=>part(i,{media:e.currentTarget.value})}/></label>
          </Show>
        </div>}</Index>
        <div class="cluster"><button onClick={()=>p.set({parts:[...p.draft.parts,{name:"",value:""}]})}><Icon name="plus"/>Add field</button>
          <button onClick={()=>p.set({parts:[...p.draft.parts,{name:"file",filename:"example.bin",base64:"",media:"application/octet-stream"}]})}><Icon name="upload"/>Add file</button></div>
        <small>Use synthetic attachments only. The entire body must fit within 256 KiB.</small>
      </Match>
      <Match when={p.draft.kind!=="empty"}>
        <Show when={p.draft.kind==="binary"}><FileField name="Binary file" issue={p.issue} receive={(data,file)=>p.set({data,media:file.type||"application/octet-stream"})}/></Show>
        <label>{p.draft.kind==="binary"?"Base64 content":"Request body"}<textarea class="code-input" spellcheck={false} rows={9} value={p.draft.data} onInput={e=>p.set({data:e.currentTarget.value})}/></label>
      </Match>
    </Switch>
  </>
}
export function Address(p:Edit){
  return <div class="cluster stretch client-address">
    <Show when={!p.socket} fallback={<input class="narrow" aria-label="Subprotocol" placeholder="Subprotocol" value={p.draft.protocol} onInput={e=>p.set({protocol:e.currentTarget.value})}/>}>
      <select aria-label="Method" value={p.draft.method} onChange={e=>p.set({method:e.currentTarget.value})}>
        <For each={methods}>{name=><option>{name}</option>}</For>
      </select>
    </Show>
    <input aria-label="Request URL" class="stretch svc-path" placeholder="/services/v1/…" spellcheck={false} value={p.draft.url} onInput={e=>p.set({url:e.currentTarget.value})}/>
  </div>
}
export function RequestFields(p:Edit){
  const [tab,open]=createSignal("Params")
  const selected=()=>p.socket&&tab()==="Body"?"Params":tab()
  return <>
    <div class="svc-nav"><For each={["Params",...(p.socket?[]:["Body"]),"Headers",...(p.target?[]:["Auth"]),"Variables"]}>{name=>
      <button aria-pressed={selected()===name} onClick={()=>open(name)}>{name}</button>}</For></div>
    <Switch>
      <Match when={selected()==="Params"}>
        <Show when={!p.target}><Pairs {...p} field="path" title="Path parameter" example="Insert {id} in the URL, then set its value here."/></Show>
        <div class="svc-base"><Pairs {...p} field="query" title="Query" example="Add filters, sort order or pagination. Repeat names to send a list."/></div>
      </Match>
      <Match when={selected()==="Body"}><Body {...p}/></Match>
      <Match when={selected()==="Headers"}>
        <Pairs {...p} field="headers" title="Header" example={p.target?"Use approved request headers or X-Fixture fields.":"For example, send X-Client-Locale with the value en."}/>
        <Show when={!p.target}><div class="svc-base"><Pairs {...p} field="cookies" title="Cookie" example="Cookies are scoped to this request. Values stay masked."/></div></Show>
      </Match>
      <Match when={selected()==="Auth"}>
        <label>Service test key ID<input type="number" min="1" placeholder="1 on the simulator" value={p.draft.key_id??""} onInput={e=>p.set({key_id:e.currentTarget.value?e.currentTarget.valueAsNumber:undefined})}/></label>
        <label>Application authorization<select value={p.draft.auth} onChange={e=>p.set({auth:e.currentTarget.value,secret:"",user:""})}>
          <option value="none">None</option><option value="bearer">Bearer token</option><option value="basic">Basic</option><option value="api_key">API key</option>
        </select></label>
        <Show when={p.draft.auth==="basic"}><label>Username<input value={p.draft.user} autocomplete="off" onInput={e=>p.set({user:e.currentTarget.value})}/></label></Show>
        <Show when={p.draft.auth!=="none"}><label>{p.draft.auth==="basic"?"Password":"Test credential"}<input type="password" value={p.draft.secret} autocomplete="off" onInput={e=>p.set({secret:e.currentTarget.value})}/></label></Show>
        <small>Use synthetic credentials. The simulator attaches your service key only to its own data port.</small>
      </Match>
      <Match when={selected()==="Variables"}>
        <Pairs {...p} field="variables" title="Variable" example="Use {{name}} in a URL, value or body. Missing variables stop the request."/>
        <label>Timeout in milliseconds<input type="number" min="20" max="60000" value={p.draft.timeout_ms} onInput={e=>p.set({timeout_ms:e.currentTarget.valueAsNumber})}/></label>
      </Match>
    </Switch>
  </>
}
