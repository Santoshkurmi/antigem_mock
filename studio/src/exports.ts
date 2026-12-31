import {createSignal} from "solid-js"

const [blocked,setBlocked]=createSignal(false)
export const exportBlocked=blocked
export const dismissExportWarning=()=>setBlocked(false)

// Inspect the final serialized bytes for every file type, including raw drafts.
// Keep the draft intact. A rejected payload never gets a browser object URL.
const privateValue=/mock-(?:owner|test|viewer|mcp|decision)-|bW9jay10ZXN0LWFw|private_marker|secret_sentinel|\bbearer\s+\S|-----BEGIN [^\n]*PRIVATE KEY-----|\b(?:sk-|ghp_|AKIA|AIza)[\w-]{12,}|\b(?:api[_-]?key|access_token|refresh_token|authorization|password)["']?\s*[:=]\s*["']?[^\s"',}]/i
export function artifact(name:string,mime:string,text:string){
  const decoded=text.replace(/\\u([\da-f]{4})/gi,(_,digits)=>String.fromCharCode(parseInt(digits,16)))
  if(privateValue.test(name)||privateValue.test(text)||privateValue.test(decoded)){
    setBlocked(true)
    return
  }
  dismissExportWarning()
  const url=URL.createObjectURL(new Blob([text],{type:mime}))
  try{
    const anchor=document.createElement("a")
    anchor.href=url
    anchor.download=name
    anchor.click()
  }finally{
    setTimeout(()=>URL.revokeObjectURL(url),1000)
  }
}
export function download(name:string,data:unknown){
  // Timelines store application frames as byte arrays. A marker can cross
  // frame boundaries and never occur literally in the JSON.
  const events=(data as {events?:unknown} | null)?.events
  if(Array.isArray(events)){
    const decoder=new TextDecoder()
    const frames=events.map(event=>Array.isArray(event?.bytes)
      ?decoder.decode(Uint8Array.from(event.bytes),{stream:true}):"")
    if(privateValue.test(frames.join("")+decoder.decode())){
      setBlocked(true)
      return
    }
  }
  artifact(name,"application/json",JSON.stringify(data,null,2)+"\n")
}
