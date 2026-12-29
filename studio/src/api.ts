import {onCleanup} from "solid-js"

export type Role = "viewer" | "owner" | "sample"
export type Clock = {now_ms:number;paused:boolean;revision:number;waiting:number;next_ms?:number}
export type Workspace = {role:Role;service:string;version:string;instance:string;project:{id?:string;revision:number;lint?:string[]};catalog:number;models:number;sessions:number;active:number;clock:Clock}
export type Provider = "openai" | "anthropic" | "gemini"
export type Model = {provider:Provider;id:string;context:number;output:number;aliases?:string[];modalities:string[];lifecycle:string;tools:boolean;stream:boolean;thinking:boolean;temperature_milli?:number;input_micros_per_million?:number;output_micros_per_million?:number}
export type Catalog = {revision:number;catalog:{schema:"antigem.catalog/v1";models:Model[]}}
export type TestKey = {id:number;until_ms?:number;pinned?:number;label?:string;scopes?:string[];models?:string[];provider?:Provider;ttl_seconds:number}
export type Run = {id:string;key_id:number;actor:string;run:string;turn:number;state:string;last_rule?:string;version:number;revision:number;indeterminate:boolean;history:string[];detached:boolean;checkpoint:boolean;pending:boolean}
export type Usage = {id:number;account:string;group?:string;model:string;work:string;attempt:number;cost:number;input:number;output:number;read:number;write:number;outcome:string}
export type Wallet = {balance:number|null;held:number;spent:number;open_streams:number;requests:number;tokens:number}
export type Rate = {input:number;output:number;cache_read?:number|null;cache_write?:number|null}
export type RulePrice = {limits:{window_ms:number;requests?:number|null;tokens?:number|null;streams?:number|null;budget?:number|null;refill?:{every_ms:number;credits:number}|null};group?:string|null;prices:Record<string,Rate>;usage:{kind:"wire_v1"|"fixed";input?:number;output?:number;reserve_output?:number|null};cache?:{prefix_messages:number;ttl_ms:number}|null;on_cancel?:string;on_failure?:string}
export type Ledger = {bindings:Record<number,string>;cache_entries:number;ledger:{policies:Record<string,RulePrice>;accounts:Record<string,Wallet>;groups:Record<string,Wallet>;revision:number;transactions:Usage[];evicted:number;pending:Record<string,unknown>}}
export type Progress = {bytes:number;items:number;wire_body_bytes:number;steps:number;approx_tokens:number;sha256:string;complete:boolean}
export type Fields = {stream?:boolean;message_count?:number;temperature?:number;max_output?:number;tools?:number;messages?:{role:string;text_bytes:number;calls:number;images:number}[];source?:Record<string,string>}
export type Writes={released_us:number;last_us:number;http_bytes:number;count:number;samples:[number,number][]}
export type Row = {
  id:number; stamp?:number; status?:number; route?:string; revision?:number; key_id?:number
  method?:string; request_bytes?:number; normalize_us?:number;delivery?:string
  frames?:number;elapsed_ms?:number;omitted?:string;fields?:Fields;captured?:boolean
  issue?:{code:string;path?:string};progress?:Progress
  decision?:{winner?:string;reason?:string;revision?:number;slot?:number;
    candidates?:{id:string;result:string;failed_field?:string;checks?:unknown[]}[]
    draw?:{chosen:string;ordinal:number;algorithm:string;source:string;delay_ms:number}}
  details?:{writes?:Writes;transition?:{before:string;after:string;waiting:boolean;turn:number;version:number;unknown:boolean}
    timeline?:{headers_ms:number;count:number;steps:{at_ms:number;event:string}[]}
    request?:{shape?:Record<string,unknown>;usage?:[number,number];work?:string;attempt:number;fault?:{id:string;kind:string;request_id:string}}}
}
export type ChangePage={finished?:{turns:number;stop:string;ms:number};oldest:number;capacity:number;evicted:number;cursor:number;gap:boolean;reset:boolean;total:number;records:Row[]}
export type Views={
  workspace:Workspace
  catalog:Catalog
  keys:{keys:TestKey[]}
  viewers:{viewers:{id:number;seconds:number}[]}
  sessions:{sessions:Run[]}
  ledger:Ledger
  clock:Clock
  captures:{enabled:boolean;count:number;remaining_ms?:number}
  faults:{revision:number;policy?:{rules:{id:string;priority:number;kind:string;account?:string;[k:string]:unknown}[];schema:string;revision:number;seed:number};history:{key_id:number;decision:{id:string;kind:string};time_ms:number}[]}
  generators:{id:number;paused:boolean;progress:Progress}[]
  requests:{records:Row[];capacity:number;evicted:number}
}
export class Failure extends Error {
  constructor(public status:number, code:string){super(code)}
}
export class Api {
  drafts = new Map<string,unknown>()
  #secret:string
  #closed=new AbortController()
  constructor(secret:string,readonly denied:()=>void){this.#secret=secret}
  dispose(){this.#secret="";this.drafts.clear();this.#closed.abort()}
  private async fetch(path:string, method:string, body?:unknown, signal?:AbortSignal, cursor?:number){
    if(!this.#secret || !/^[a-z0-9_/-]+$/.test(path))throw new Failure(401,"Session locked")
    const headers:Record<string,string>={Authorization:"Bearer "+this.#secret}
    if(body!==undefined)headers["Content-Type"]="application/json"
    if(cursor!==undefined)headers["Last-Event-ID"]=String(cursor)
    const result=await fetch("/control/v1/"+path,{
      method,headers,body:body===undefined?undefined:typeof body==="string"?body:JSON.stringify(body),credentials:"omit",
      cache:"no-store",redirect:"error",referrerPolicy:"no-referrer",
      signal:AbortSignal.any([this.#closed.signal,signal??AbortSignal.timeout(path==="editor"?20000:8000)])})
    if(!result.ok){
      if(result.status===401)this.denied()
      const error=await result.json().catch(()=>({}))
      throw new Failure(result.status,typeof error?.error?.code==="string"?error.error.code:"Request failed")
    }
    return result
  }
  get<K extends keyof Views>(name:K):Promise<Views[K]>{return this.read(name)}
  async read<T>(path:string):Promise<T>{return (await this.fetch(path,"GET")).json()}
  async post<T=unknown>(path:string,value:unknown):Promise<T>{return (await this.fetch(path,"POST",value)).json()}
  async remove(path:string){return (await this.fetch(path,"DELETE")).json()}
  async playStream(document:unknown,signal:AbortSignal){return this.fetch("streams","POST",{action:"play",document},signal)}
  async changes(cursor:number|undefined,signal:AbortSignal,publish:(page:ChangePage)=>void){
    const res=await this.fetch("events","GET",undefined,signal,cursor)
    if(!res.body||!res.headers.get("content-type")?.startsWith("text/event-stream"))throw new Error()
    const reader=res.body.pipeThrough(new TextDecoderStream()).getReader()
    let text=""
    try{
      for(;;){
        const {done,value}=await reader.read()
        if(done)return
        text+=value
        if(text.length>1024*1024)throw new Failure(413,"Event too large")
        let boundary
        while((boundary=text.indexOf("\n\n"))>=0){
          const packet=text.slice(0,boundary)
          text=text.slice(boundary+2)
          const data=packet.split("\n").find(l=>l.startsWith("data: "))
          if(data&&!signal.aborted)publish(JSON.parse(data.slice(6)))
        }
      }
    }finally{await reader.cancel().catch(()=>{})}
  }
}
export function every(ms:number,run:()=>void){
  const timer=window.setInterval(run,ms)
  onCleanup(()=>clearInterval(timer))
}
export const label=(code:string)=>code.replaceAll("_"," ")
export const number=(n?:number|null)=>n?.toLocaleString("en-US")??"—"
export const result=(r:Row)=>r.delivery??((r.status??0)>=400?"rejected":r.omitted?"omitted":"inspected")
export const failed=(r:Row)=>(r.status??0)>=400||["interrupted","canceled","rejected","failed","incomplete","faulted"].includes(result(r))
export const duration=(r:Row)=>r.elapsed_ms!==undefined?r.elapsed_ms+" ms":r.normalize_us!==undefined?r.normalize_us+" µs":"—"
export const route=(r:Row)=>({"openai.chat":"/v1/chat/completions","openai.inspect":"/v1/inspect",responses:"/v1/responses",messages:"/v1/messages",generate_content:"generateContent",interactions:"/v1beta/interactions"} as Record<string,string>)[r.route??""]??r.route??"Unknown"
export const errorText=(error:unknown)=>error instanceof Failure?label(error.message):"The local service is unavailable."
export async function copy(text:string){
  await navigator.clipboard.writeText(text)
}
export function download(name:string,data:unknown){
  const url=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)+"\n"],{type:"application/json"}))
  const anchor=document.createElement("a")
  anchor.href=url
  anchor.download=name
  anchor.click()
  setTimeout(()=>URL.revokeObjectURL(url),1000)
}
