// Supply a transport that owns its destination and authentication.
// Example: await invoke(collection, "shop.data.orders.create", send,
//   {body:{items:[{id:"p1",quantity:1}]}})
export async function invoke(collection, operation, send, input = {}) {
  const request = collection.requests.find(v => v.operation === operation)
  if (!request || !request.path.startsWith("/") || request.path.startsWith("//"))
    throw new Error("unknown operation")
  const path = request.path.replace(/\{([^}]+)\}/g, (_, key) => {
    const value = input.path?.[key]
    if (value == null || !/^[a-zA-Z0-9_-]+$/.test(String(value))) throw new Error("path parameter required")
    return encodeURIComponent(String(value))
  })
  return send({service: request.service, method: request.method, path,
    query: input.query ?? [], headers: input.headers ?? [], media: request.media,
    body: input.body === undefined ? request.example ?? undefined : input.body})
}
