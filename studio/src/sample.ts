import type {Row,Workspace} from "./api"

export const demo:Workspace={role:"sample",service:"127.0.0.1",instance:"sample",version:"sample",
  project:{id:"Support sandbox",revision:3},catalog:2,models:6,sessions:2,active:0,clock:{now_ms:5280,paused:true,revision:0,waiting:0}}
export const exampleRows:Row[]=Array.from({length:28},(_,i)=>{
  const id=28-i
  const error=[4,12,22,25].includes(id)
  const route=["openai.chat","messages","responses","generate_content","openai.chat"][i%5]
  const winner=error?"throttle":i%5===2?"note-lookup":i%5===3?"support":"greeting"
  const stream=!error&&i%3!==1
  const ms=error?9:[348,72,227,124,42,282,64,36][i%8]!
  return {id,route,stamp:id,key_id:1+i%3,revision:2,method:"POST",status:error?429:200,delivery:error?"rejected":"completed",
    elapsed_ms:ms,frames:stream?5:0,request_bytes:214+53*i,
    fields:{stream,message_count:1+2*(i%4),temperature:.6,max_output:1024,tools:i%3},
    decision:{revision:3,winner,candidates:[{id:"throttle",result:error?"selected":"no_match"},{id:"greeting",result:winner==="greeting"?"selected":"no_match"}]},
    details:{request:{work:"request",attempt:1,usage:[14+3*i,32+2*i],shape:{stream,model:{bytes:6},messages:{items:1+2*(i%4)}}},
      timeline:stream?{headers_ms:0,count:5,steps:["start","text","text","stop","end"].map((event,j)=>({event,at_ms:Math.round(j*ms/4)}))}:undefined}}
})
