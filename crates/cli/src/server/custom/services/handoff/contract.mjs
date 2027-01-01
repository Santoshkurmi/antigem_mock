// Pure checks over responses supplied by the consuming application's tests.
function requireThat(ok, message) {
  if (!ok) throw new Error(message)
}
function normalize(x) {
  if (Array.isArray(x)) return x.map(normalize)
  return x && typeof x === "object" ?
    Object.fromEntries(Object.keys(x).sort().map(k => [k,normalize(x[k])])) : x
}
const same = (a,b) => JSON.stringify(normalize(a)) === JSON.stringify(normalize(b))
function matches(s,v,path) {
  if (!s) return
  const type = v === null ? "null" : Array.isArray(v) ? "array" : typeof v
  const types = [].concat(s.type ?? [])
  requireThat(!types.length || types.includes(type) ||
    (types.includes("integer") && Number.isSafeInteger(v)), path+" type")
  if (s.enum) requireThat(s.enum.some(item=>same(item,v)),path+" enum")
  if ("const" in s) requireThat(same(s.const,v),path+" constant")
  if (type === "number") {
    if ("minimum" in s) requireThat(v>=s.minimum,path+" minimum")
    if ("maximum" in s) requireThat(v<=s.maximum,path+" maximum")
  }
  if (type === "object") {
    for (const key of s.required ?? []) requireThat(Object.hasOwn(v,key),path+" missing "+key)
    for (const [key,val] of Object.entries(v)) {
      if (Object.hasOwn(s.properties ?? {},key)) matches(s.properties[key],val,path+"."+key)
      else requireThat(s.additionalProperties !== false,path+" extra "+key)
    }
  }
  if (type === "array") {
    if (s.minItems != null) requireThat(v.length >= s.minItems,path+" item minimum")
    if (s.maxItems != null) requireThat(v.length <= s.maxItems,path+" item maximum")
    v.forEach((item,i)=>matches(s.items,item,path+"["+i+"]"))
  }
}
export function verifyOperation(bundle,id,observed) {
  requireThat(bundle.source===observed.source,"stale source")
  requireThat(Object.hasOwn(bundle.operations,id),"missing operation")
  const op=bundle.operations[id]
  requireThat(observed.success?.status===op.status,id+" status")
  if (op.input) matches(op.input,observed.request,"request")
  matches(op.output,observed.success.body,"response")
  requireThat(Array.isArray(observed.failures) && observed.failures.includes(op.probe),id+" missing failure path")
  requireThat(same(observed.defaults??{},op.defaults),id+" changed default")
  return op.tests
}
export function verifyAll(bundle,results) {
  return Object.keys(bundle.operations).flatMap(id=>verifyOperation(bundle,id,results[id]??{}))
}
