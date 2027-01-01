import type {Graph} from "./flow-editor"
import type {Api} from "./api"
export type Dict=Record<string,unknown>
export type Example={name:string;title:string;detail:string}
export type Rule={id:string;priority?:number;when?:Dict;mode?:string;choices:Dict[]}
export type Endpoint={id:string;path:string;method:string;auth:string;extract?:Record<string,string>;response:{status:number;framing:string;records:unknown[];repeat?:number;headers?:Record<string,string>;event?:string}}
export type Profile={id:string;workflows?:Graph;scheduler?:{tenant:string;events:Dict;callback_account:string;inbox:Dict};kind:string;config?:Dict;document?:{schema:string;routes:Endpoint[]};conditions?:Record<string,Dict>;contracts?:Record<string,Dict>;behaviors?:Record<string,{branches:Rule[];seed?:number}>;database?:{mount:string;collections:Record<string,Dict>};uploads?:Dict;identity?:Dict}
export type Project={id:string;schema:string;services:Profile[]}
export type History={revision:number;route:string;status:number;media:string;bytes:number;selection?:{branch:string;choice:number;candidates:Dict[]};delivery?:{state:string;chunks:number;offered_bytes:number}}
export type View={revision:number;websocket?:boolean;active?:Project;restore:boolean;storage:string;decisions:History[]}
export type Review={review:string;revision:number;diff:{added:string[];removed:string[];changed:string[]};project:Project;generated_routes?:Record<string,{path:string;method:string}[]>;lint:Dict[];decision?:History;response?:{base64:string;headers:Record<string,string>};comparison?:{changed:string[];decision:History;same_body:boolean;first_byte?:number};validation?:Dict}
export type Job={id:string;revision:number;service:string;route:string;actor?:string;pending?:string;suggested?:string;state:string;sent:number;frames:number;finished:boolean;remaining_ms:number}
export type Grant={name:string;preset?:string;allowed?:string[];scopes:string[];generation:number;remaining:number;seconds:number;review:boolean;approved?:string;pending?:{digest:string;operation:Dict}}
export type Desk={revision:number;presets:string[];grants:Grant[];capabilities:string[];receipts:{id:number;actor:string;action:string;status:number;digest:string}[]}
export type Task=(job:()=>Promise<void>)=>Promise<void>
export const methods=["GET","POST","PUT","PATCH","DELETE","HEAD","OPTIONS"]
export const templates:Example[]=[
  {name:"drift",title:"Quote analysis",detail:"Field changes, variants & regression tests"},
  {name:"pricing",title:"Order pricing",detail:"Conditional responses, retry & latency"},
  {name:"shop",title:"Persistent shop",detail:"SQLite, products, favorites & checkout"},
  {name:"jobs",title:"Scheduled shop",detail:"Durable jobs, callbacks & retries"},
  {name:"mixed",title:"Connected shop",detail:"Checkout, receipt query, chat, media and telemetry"},
  {name:"journey",title:"Order journey",detail:"Checkout, live notification & chat status"},
  {name:"workflow",title:"Shop with flows",detail:"Visual checkout, parallel pricing & stock"},
  {name:"buyers",title:"Buyer checkout",detail:"Login, inventory, cookies & order tests"},
  {name:"booking",title:"Delivery booking",detail:"Validation, defaults & errors"},
  {name:"forms",title:"Product search",detail:"Filters, forms, headers & cookies"},
  {name:"login",title:"Buyer accounts",detail:"Roles, tokens & protected orders"},
  {name:"uploads",title:"Image upload",detail:"Multipart, images & receipts"},
  {name:"grpc",title:"gRPC station",detail:"Binary samples and streaming calls over HTTP/2"},
  {name:"documents",title:"Document exchange",detail:"Text, quoted CSV, XML and SOAP messages"},
  {name:"compat",title:"HTTP compatibility",detail:"TLS, browser requests and protocol checks"},
  {name:"graphql",title:"GraphQL shop",detail:"Typed product pages, purchases and stock changes"},
  {name:"mqtt",title:"Weather station",detail:"MQTT devices, sessions and topic permissions"},
  {name:"peers",title:"Local devices",detail:"TCP meters and UDP beacons"},
  {name:"socketio",title:"Socket.IO rooms",detail:"Polling, upgrades, namespaces and recovery"},
  {name:"sockets",title:"WebSocket rooms",detail:"Live messages, delivery and reconnect"},
  {name:"manual",title:"Live support",detail:"Manual text and handoff"},
  {name:"inventory",title:"Inventory",detail:"Simple parameter matching"}
]
export const operation=<T>(api:Api,op:Dict)=>api.post<T>("service-operators",{command:"owner",operation:op})
export function blank(n:number):Endpoint{
  return {id:"endpoint"+n,method:"GET",path:"/sample-"+n,auth:"default",extract:{},
    response:{status:200,framing:"json",records:[{ok:true}]}}
}
export function sampleFor(s:Profile,e?:Endpoint):Dict{
  const base={account:e?.auth??"default",method:e?.method??"GET",target:"/services/v1/"+s.id+(e?.path??"").replace(/\{[^}]+\}/g,"1")}
  if(!e)return base
  const demo:Record<string,Dict>={
    quote:s.id==="pricing"?{body:{tier:"vip",comment:"sample"}}:{target:base.target+"?tag=sale&filter[price][gte]=5",body:{order:{item:"p123",qty:3},details:true},headers:[["X-Client-Locale","en"]],timeline:{turn:1,actor:"slow"}},
    lookup:{target:base.target+"?region=north"},
    book:{body:{start:10,end:11,quantity:"3"}},
    search:{target:base.target+"?tag=sale&filter[price][gte]=5",content_type:"application/x-www-form-urlencoded",raw:"q=notebook&active=false"},
    orders:{target:"/services/v1/"+s.id+"/shops/north/buyers/ada/orders",principal:{subject:"ada",scheme:"bearer"}},
    photo:{fixture:((s.uploads?.photo as Dict)?.fixtures as Dict[]|undefined)?.[0]}
  }
  return {...base,...demo[e.id]}
}
