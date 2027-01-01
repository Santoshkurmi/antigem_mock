import type {Api} from "./api"

export type Book={id:string;revision:number;project:string;source:string;generator:string;stale:boolean;operations:number;files:{format:string;bytes:number;sha256:string}[]}
type Chunk={offset:number;text:string;next:number|null;sha256:string}

export async function readPages(api:Api,action:string,id:string,format:string){
  let offset:number|null=0,text="",digest=""
  while(offset!==null){
    const part:Chunk=await api.post<Chunk>("services",{action,id,format,offset})
    if(part.offset!==offset||part.next!==null&&part.next<=offset||text.length>524288)throw new Error("Invalid document page")
    if(digest&&part.sha256!==digest)throw new Error("The selected file changed")
    digest=part.sha256
    text+=part.text
    offset=part.next
  }
  const bytes=new TextEncoder().encode(text)
  const hash=new Uint8Array(await crypto.subtle.digest("SHA-256",bytes))
  if(Array.from(hash,b=>b.toString(16).padStart(2,"0")).join("")!==digest)throw new Error("The file digest changed")
  return text
}
