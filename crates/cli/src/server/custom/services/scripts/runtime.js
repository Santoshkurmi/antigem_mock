// Compiled by a fresh QuickJS context, with only JSON strings crossing the process boundary.
(function(raw) {
  "use strict"
  const input = JSON.parse(raw)
  const spec = input.spec
  const context = input.context
  const finite = Number.isFinite
  const encode = JSON.stringify
  const stringify = value => encode(value, (_key, item) => {
    if (item === undefined || typeof item === "function" || typeof item === "symbol" ||
      (typeof item === "number" && !finite(item))) disabled()
    return item
  })
  const has = Function.call.bind(Object.prototype.hasOwnProperty)
  const compile = Function
  const source = compile("api", '"use strict";\n' + spec.source)
  if (input.lint) return '{"lint":true}'
  const disabled = () => { throw new Error("permission") }
  const freeze = value => {
    if (value && typeof value === "object") {
      for (const child of Object.values(value)) freeze(child)
      Object.freeze(value)
    }
    return value
  }
  freeze(input)
  const available = spec.access
  const assertions = [], events = [], variables = Object.create(null)
  const checkpoints = []
  const stop = Object.freeze({})
  let seed = spec.seed >>> 0
  const random = () => {
    if (!available.includes("random")) disabled()
    seed = (Math.imul(seed,1664525)+1013904223) >>> 0
    return seed/4294967296
  }
  const api = Object.create(null)
  for (const key of ["request","response","value","event"]) {
    Object.defineProperty(api, key, {get: () => {
      if (!available.includes(key)) disabled()
      return context[key]
    }})
  }
  api.now = () => available.includes("clock") ? context.now_ms : disabled()
  api.random = random
  api.vars = Object.freeze({
    get(name) {
      if (!spec.variables.includes(name)) disabled()
      return has(variables,name) ? variables[name] : context.variables[name]
    },
    set(name,value) {
      if (!spec.variables.includes(name) || typeof value !== "string") disabled()
      variables[name] = value
    }
  })
  api.db = Object.freeze({
    get(table,id) {
      const row = context.rows.find(v => v.table === table && v.id === id)
      if (!row) disabled()
      return row.data
    }
  })
  api.assert = (name,pass) => {
    if (!available.includes("assert") || typeof pass !== "boolean" || assertions.length >= 16) disabled()
    assertions.push({name,passed:pass})
  }
  api.emit = (name,data) => {
    if (!spec.events.includes(name) || events.length >= 8) disabled()
    events.push({name,data})
  }
  api.checkpoint = (name,value) => {
    if (!available.includes("debug") || checkpoints.length >= 16) disabled()
    checkpoints.push(name)
    if (input.breakpoint === name) {
      stopAt = {name,value}
      throw stop
    }
  }
  let stopAt = null
  Object.defineProperty(Math,"random",{value:random,writable:false,configurable:false})
  for (const key of ["eval","Function","Promise"]) {
    Object.defineProperty(globalThis,key,{value:undefined,writable:false,configurable:false})
  }
  for(const x of [Object.prototype,Array.prototype,String.prototype,Number.prototype,
    Boolean.prototype,Math,JSON,Object,Array]) Object.freeze(x)
  Object.freeze(api)
  let value
  try {
    value = source(api)
    if (value === undefined || (value !== null && typeof value.then === "function")) disabled()
  } catch(error) {
    if (error !== stop) throw error
  }
  if (stopAt) return stringify({paused:stopAt,checkpoints})
  return stringify({value, assertions, events, variables, checkpoints})
})
