// The Python supervisor supplies disposable test keys over stdin. No owner key.
import assert from "node:assert/strict"
import {readFileSync} from "node:fs"
import {createHash} from "node:crypto"
import {fileURLToPath} from "node:url"

type Peer={base:string; key:string}
const {preview,tools,large,slow}:Record<string,Peer>=JSON.parse(readFileSync(0,"utf8"))
const prior=process.argv[2]==="prior"
assert(prior || process.argv[2]==="current")
const names=prior ? ["openai-prior","anthropic-prior","google-prior"] : ["openai","@anthropic-ai/sdk","@google/genai"]
const versions=names.map(name=>JSON.parse(readFileSync(fileURLToPath(new URL("./node_modules/"+name+"/package.json",import.meta.url)),"utf8")).version)
assert.deepEqual(versions,prior?["7.81.0","1.24.0","3.11.1"]:["7.82.1","1.25.0","3.12.0"])
const {default:OpenAI}=await import(names[0]) as typeof import("openai")
const {default:Anthropic}=await import(names[1]) as typeof import("@anthropic-ai/sdk")
const {GoogleGenAI,ApiError}=await import(names[2]) as typeof import("@google/genai")
const digest=(s:string)=>createHash("sha256").update(s,"utf8").digest("hex")
const wire:unknown[]=[]
let observe=false
const checked=(s:Peer)=>async(input:RequestInfo|URL,init?:RequestInit)=>{
  const req=new Request(input,init)
  const url=new URL(req.url)
  assert(/^http:\/\/127\.0\.0\.1:[0-9]+$/.test(s.base)&&url.origin===s.base)
  if(observe){
    assert.equal(req.method,"POST")
    const body=await req.clone().text()
    assert(!body.includes(s.key))
    wire.push([url.pathname+url.search,req.headers.get("anthropic-version"),body])
  }
  return fetch(req,{redirect:"error"})
}
const oa=(s:Peer,base="/openai/v1",maxRetries=0)=>new OpenAI({
  baseURL:s.base+base,apiKey:s.key,timeout:9000,maxRetries,fetch:checked(s)})
const an=(s:Peer,version="2026-10-21")=>new Anthropic({
  baseURL:s.base+"/anthropic",apiKey:s.key,timeout:9000,maxRetries:0,fetch:checked(s),
  defaultHeaders:{"anthropic-version":version}})
const gg=(s:Peer,apiVersion="v1beta")=>new GoogleGenAI({
  apiKey:s.key,apiVersion,httpOptions:{baseUrl:s.base+"/gemini",timeout:9000,retryOptions:{attempts:1},fetch:checked(s)}})
const messages=(content:string)=>[{role:"user" as const,content}]
const model="demo-a"
const hello={model,messages:messages("Hello")}
const open=oa(preview),claude=an(preview),google=gg(preview)
observe=true
const c=await open.chat.completions.create(hello)
const plain=[[c.choices[0].message.content,c.usage?.total_tokens]]
for(const base of ["/openai/v1","/openresponses/v1"]){
  const r=await oa(preview,base).responses.create({model,input:"Hello"})
  plain.push([r.output_text,r.usage?.total_tokens])
}
for(const version of ["2023-06-01","2026-10-21"]){
  const m=await an(preview,version).messages.create({...hello,max_tokens:128})
  const block=m.content[0]
  assert(block.type==="text")
  plain.push([block.text,m.usage.input_tokens+m.usage.output_tokens])
}
for(const version of ["v1","v1beta"]){
  const g=await gg(preview,version).models.generateContent({model,contents:"Hello"})
  plain.push([g.text??"",g.usageMetadata?.totalTokenCount])
}
observe=false
async function streams(s:Peer,prompt:string){
  const answers:string[]=[],counts:number[]=[]
  let text="",events=0,usage=0
  for await(const e of await oa(s).chat.completions.create({model,messages:messages(prompt),stream:true,stream_options:{include_usage:true}})){
    text+=e.choices[0]?.delta?.content??""
    events++
    if(e.usage)usage=e.usage.total_tokens
  }
  assert.equal(usage,7)
  answers.push(digest(text));counts.push(events)
  text="";events=0
  let terminal=false
  for await(const e of await oa(s).responses.create({model,input:prompt,stream:true})){
    if(e.type==="response.output_text.delta")text+=e.delta
    if(e.type==="response.completed"){terminal=true;assert.equal(e.response.usage?.total_tokens,7)}
    events++
  }
  assert(terminal)
  answers.push(digest(text));counts.push(events)
  const a=an(s).messages.stream({model,messages:messages(prompt),max_tokens:128})
  events=0
  for await(const _ of a)events++
  const m=await a.finalMessage()
  assert.equal(m.usage.input_tokens+m.usage.output_tokens,7)
  answers.push(digest(m.content.map(b=>b.type==="text"?b.text:"").join("")));counts.push(events)
  text="";events=0;usage=0
  for await(const e of await gg(s).models.generateContentStream({model,contents:prompt})){
    text+=e.text??"";events++
    if(e.usageMetadata)usage=e.usageMetadata.totalTokenCount??0
  }
  assert.equal(usage,7)
  answers.push(digest(text));counts.push(events)
  return {answers,counts}
}
const normal=await streams(preview,"Hello")
const long=await streams(large,"Long")
const tool={name:"read_note",parameters:{type:"object" as const,properties:{id:{type:"integer"}},required:["id"]}}
const params={model:"demo-b",messages:messages("Notes")}
const toolInputs:unknown[]=[],args=["",""],order:number[]=[]
for await(const chunk of await oa(tools).chat.completions.create({...params,tools:[{type:"function",function:tool}],stream:true})){
  for(const fn of chunk.choices[0].delta.tool_calls??[]){
    if(fn.function?.name)assert.equal(fn.function.name,tool.name)
    if(fn.function?.arguments){args[fn.index]+=fn.function.arguments;order.push(fn.index)}
  }
}
assert.deepEqual(order,[0,1,0,1])
toolInputs.push(args.map(v=>JSON.parse(v)))
const response=await oa(tools).responses.create({model:"demo-b",input:"Notes",tools:[{type:"function",...tool,strict:false}],stream:true})
for await(const e of response){
  if(e.type==="response.completed"){
    const items=e.response.output.filter(b=>b.type==="function_call")
    assert(items.every(b=>b.name===tool.name&&b.call_id!==b.id))
    toolInputs.push(items.map(b=>JSON.parse(b.arguments)))
  }
}
const msg=await an(tools).messages.stream({...params,max_tokens:128,tools:[{name:tool.name,input_schema:tool.parameters}]}).finalMessage()
toolInputs.push(msg.content.filter(b=>b.type==="tool_use").map(b=>b.input))
const g=await gg(tools).models.generateContent({model:"demo-b",contents:"Notes",config:{
  tools:[{functionDeclarations:[{name:tool.name,parametersJsonSchema:tool.parameters}]}],automaticFunctionCalling:{disable:true}}})
toolInputs.push(g.functionCalls?.map(b=>b.args))
const errors:string[]=[]
async function denied(fn:()=>Promise<unknown>,status:number,kind:Function){
  try{await fn()}catch(e){
    assert(e instanceof kind && (e as {status?:number}).status===status,"unexpected client error "+(e as Error).name+" "+(e as {status?:number}).status)
    errors.push(e.constructor.name)
    return
  }
  assert.fail("invalid operation accepted")
}
await denied(()=>open.chat.completions.create({...hello,model:"no-such-model"}),404,OpenAI.NotFoundError)
await denied(()=>open.responses.create({model,input:"Hello",background:true}),400,OpenAI.BadRequestError)
await denied(()=>claude.messages.create({...hello,max_tokens:0}),400,Anthropic.BadRequestError)
await denied(()=>google.models.generateContent({model,contents:"Hello",config:{candidateCount:9}}),400,ApiError)
const retry=await oa(preview,"/openai/v1",1).chat.completions.create({model,messages:messages("Throttle")})
assert.equal(retry.choices[0].message.content,"Retry accepted.")
let partial="",lost=false
try{
  for await(const part of await open.chat.completions.create({model,messages:messages("Interrupt"),stream:true})){
    partial+=part.choices[0]?.delta?.content??""
  }
}catch(e){
  lost=e instanceof Error && ["TypeError","Error","APIError"].includes(e.name)
}
assert(lost&&!partial.includes("local client"),"lost delivery reported as success")
const slowStream=await oa(slow).chat.completions.create({...hello,stream:true})
let canceled=false
for await(const chunk of slowStream){
  if(chunk.choices[0].delta.content){slowStream.controller.abort();canceled=true;break}
}
assert(canceled)
assert.equal((await open.chat.completions.create(hello)).choices[0].finish_reason,"stop")
console.log(JSON.stringify({versions,plain,wire,normal,long,toolInputs,errors,lost,canceled}))
