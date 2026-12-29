import {Doc,Json,list,obj,word} from "./doc"

export type Point=[number,number]
export type Layout=Record<string,Point>
export const width=176,height=79

// Assign acyclic first-visit layers, then extend them for all forward
// dependencies. A backward control link doesn't move its target forever.
export function layout(flow:Doc):Layout{
  const nodes=obj(flow.nodes)
  const ranks=new Map<string,number>()
  const visiting=new Set<string>()
  const backward=new Set<string>()
  function visit(id:string,level:number){
    if(ranks.has(id)||!Object.hasOwn(nodes,id))return
    ranks.set(id,level)
    visiting.add(id)
    for(const to of Object.values(obj(obj(nodes[id]).links))){
      const target=word(to)
      if(visiting.has(target))backward.add(id+"/"+target)
      else visit(target,level+1)
    }
    visiting.delete(id)
  }
  visit(word(flow.entry),0)
  for(const id of Object.keys(nodes))visit(id,0)
  for(let i=0;i<ranks.size;i++){
    let moved=false
    for(const [id,rank] of ranks){
      for(const v of Object.values(obj(obj(nodes[id]).links))){
        const to=word(v)
        if(backward.has(id+"/"+to)||!ranks.has(to)||ranks.get(to)!>rank)continue
        ranks.set(to,rank+1)
        moved=true
      }
    }
    if(!moved)break
  }
  const levels=new Map<number,string[]>()
  for(const [id,n] of ranks)levels.set(n,[...levels.get(n)??[],id])
  const cols=Math.max(2,...[...levels.values()].map(line=>line.length))
  const result:Layout=Object.create(null)
  for(const [level,ids] of levels)ids.forEach((id,i)=>{
    result[id]=[50+((cols-ids.length)/2+i)*(width+40),34+level*(height+54)]
  })
  return result
}
export function edge(from:Point,to:Point){
  const x=from[0]+width/2,y=from[1]+height,a=to[0]+width/2,b=to[1]-5
  const mid=(y+b)/2
  if(y<b)return {path:`M${x} ${y} C${x} ${mid}, ${a} ${mid}, ${a} ${b}`,label:[(x+a)/2+4,mid-5] as Point}
  const right=Math.max(from[0],to[0])+width+21
  return {path:`M${x} ${y} V${y+14} H${right} V${b-10} H${a} V${b}`,label:[right+3,mid] as Point}
}
export const kinds=["request","condition","choose","reply","wait","manual","loop","tool","parallel","join","assert","timeout","jump","subflow","end"] as const
export type Kind=(typeof kinds)[number]
export const ports=(node:Doc):string[]=>{
  switch(node.kind){
    case "end":return []
    case "choose":return [...list(node.cases).map(v=>word(obj(v).port)),"otherwise"]
    case "condition":return ["yes","no"]
    case "parallel":return Object.keys(obj(node.links))
    case "loop":return ["body","done"]
    case "join":case "tool":case "manual":return ["next","timeout"]
    default:return ["next"]
  }
}
export function makeNode(kind:Kind,key:string):Doc{
  const simple:Record<Kind,Doc>={
    request:{into:key,value:"New request"},reply:{value:"Response"},wait:{ms:50},condition:{field:key,equals:"yes"},
    choose:{field:key,cases:[{port:"yes",equals:"yes"}]},manual:{into:key,timeout_ms:5000},tool:{name:"read_note",into:key,timeout_ms:500,args:{}},
    loop:{limit:3},parallel:{join:"",links:{left:"",right:""}},join:{timeout_ms:5000,take:{}},timeout:{},
    assert:{field:key,equals:"ready"},jump:{},subflow:{flow:"",bind:{},into:key},end:{value:"Done"}
  }
  return {kind,...simple[kind]}
}
export function emptyFlow():Doc{
  return {entry:"start",output:"text",vars:{answer:"text"},params:{},nodes:{start:{kind:"request",into:"answer",value:"Hello",links:{next:"done"}},done:{kind:"end",value:{ref:"answer"}}}}
}
export function formatValue(v:Json|undefined){return typeof v==="string"?v:JSON.stringify(v)}
