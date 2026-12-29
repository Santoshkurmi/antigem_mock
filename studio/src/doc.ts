import {Api} from "./api"

export type Json=null|number|boolean|string|Doc|Json[]
export type Doc={[key:string]:Json}
export const obj=(v?:Json):Doc=>typeof v==="object"&&v!==null&&!Array.isArray(v)?v:{}
export const list=(v?:Json):Json[]=>Array.isArray(v)?v:[]
export const word=(v?:Json,def="")=>typeof v==="string"?v:def
export const num=(v?:Json,def=0)=>typeof v==="number"?v:def
export const pretty=(v:unknown)=>JSON.stringify(v,null,2)
export function withItem<T>(rows:T[],n:number,value:T){const next=rows.slice();next[n]=value;return next}
export function without(d:Doc,...names:string[]){const next={...d};for(const k of names)delete next[k];return next}
export function differences(before:Json,after:Json,at="",changes:string[]=[]){
  if(before===after||changes.length>=64)return changes
  if(typeof before==="object"&&before!==null&&typeof after==="object"&&after!==null&&Array.isArray(before)===Array.isArray(after)){
    const a=before as Doc,b=after as Doc
    for(const key of new Set([...Object.keys(a),...Object.keys(b)])){
      if(!Object.hasOwn(a,key)||!Object.hasOwn(b,key)){
        if(changes.length<64)changes.push((Object.hasOwn(b,key)?"+ ":"− ")+at+"/"+key)
      }else differences(a[key]!,b[key]!,at+"/"+key,changes)
    }
  }else changes.push("~ "+(at||"/"))
  return changes
}
export type Source={revision:number;document?:Doc;read_only?:boolean;fingerprint?:string}
export type Inspection={valid:boolean;read_only:boolean;document?:Doc;yaml?:string;json:string;warnings?:string[];issues?:{path:string;code:string}[];fingerprint?:string}
export type Evaluation={decision:{winner?:string;reason?:string;candidates:{id:string;result:string;failed_field?:string;checks?:unknown[]}[];expansion?:Doc};distribution?:{draws:number;counts:number[]};plan:Json;sample?:{count:number;values:Json[]};digest:string}
export type Sample={preview:{iterations:number;maximum_steps:number;maximum_items:number;maximum_bytes:number;exact_bytes?:number};samples:{method:string;bytes:number;read:number;regions:{offset:number;row?:number;text:string;elided:boolean}[]};tick_ms:number}
export type Tab="Rules"|"Loops"|"Test input"|"JSON"|"YAML"
export type AuthorContext={api:Api;document:Doc;edit:(next:Doc)=>void;index:number;select:(i:number)=>void;go:(tab:Tab)=>void;evaluate:(path?:string)=>Promise<void>;evaluation?:Evaluation;error:(text:string)=>void}
export function chunks(text:string){
  const result=[]
  for(let i=0;i<text.length;){
    let end=Math.min(text.length,i+12000)
    if(text.charCodeAt(end-1)>=0xd800&&text.charCodeAt(end-1)<=0xdbff)end--
    result.push(text.slice(i,end))
    i=end
  }
  return result
}
export const helloRequest=()=>({model:"demo-a",messages:[{role:"user",content:"Hello"}]})
export function fixture(name:string){
  const body:Doc=helloRequest()
  if(name==="lost-confirmation"){
    body.model="demo-b";body.messages=[{role:"user",content:"fix the status"}]
    body.tools=["read_file","replace_text"].map(tool=>({type:"function",function:{name:tool,parameters:{type:"object"}}}))
  }
  if(name==="one-gib"||name==="long-run"){
    body.model="long-text";body.stream=true
    body.messages=[{role:"user",content:name==="one-gib"?"Emit the large ledger":"Generate the field report"}]
  }
  if(name==="templates")body.messages=[{role:"user",content:"Markdown"}]
  return pretty(body)
}
