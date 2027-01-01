import {Show,lazy,Suspense} from "solid-js"
import type {Api} from "./api"
import type {Dict,Profile,View} from "./service-types"

export type EditorProps={api:Api;revision:number;service:Profile;base:string;change:(v:Dict)=>void;issue:(s:string)=>void;open:()=>void}
export type ClientProps={api:Api;project:View;base:string}
export const protocols:Record<string,string>={grpc:"gRPC",documents:"Documents",compat:"HTTPS",graphql:"GraphQL",mqtt:"MQTT",socket_io:"Socket.IO",peer:"TCP and UDP"}
const RpcClient=lazy(()=>import("./grpc"))
const RpcEditor=lazy(()=>import("./grpc").then(m=>({default:m.Editor})))
const DocumentClient=lazy(()=>import("./documents"))
const DocumentEditor=lazy(()=>import("./documents").then(m=>({default:m.Editor})))
const CompatClient=lazy(()=>import("./compat"))
const CompatEditor=lazy(()=>import("./compat").then(m=>({default:m.Editor})))
const GraphClient=lazy(()=>import("./graphql"))
const GraphEditor=lazy(()=>import("./graphql").then(m=>({default:m.Editor})))
const MqttClient=lazy(()=>import("./mqtt"))
const MqttEditor=lazy(()=>import("./mqtt").then(m=>({default:m.Editor})))
const PeerClient=lazy(()=>import("./peers"))
const PeerEditor=lazy(()=>import("./peers").then(m=>({default:m.Editor})))
const SocketIO=lazy(()=>import("./socketio"))
const IOEditor=lazy(()=>import("./socketio").then(m=>({default:m.Editor})))
export function ProtocolEditor(p:EditorProps){
  return <Suspense fallback={<small>Loading editor…</small>}>
    <Show when={p.service.kind==="grpc"}><RpcEditor {...p}/></Show>
    <Show when={p.service.kind==="documents"}><DocumentEditor {...p}/></Show>
    <Show when={p.service.kind==="compat"}><CompatEditor {...p}/></Show>
    <Show when={p.service.kind==="graphql"}><GraphEditor {...p}/></Show>
    <Show when={p.service.kind==="mqtt"}><MqttEditor {...p}/></Show>
    <Show when={p.service.kind==="peer"}><PeerEditor {...p}/></Show>
    <Show when={p.service.kind==="socket_io"}><IOEditor {...p}/></Show>
  </Suspense>
}
export function ProtocolClient(p:ClientProps&{kind:string}){
  return <Suspense fallback={<small>Loading client…</small>}>
    <Show when={p.kind==="grpc"}><RpcClient {...p}/></Show>
    <Show when={p.kind==="documents"}><DocumentClient {...p}/></Show>
    <Show when={p.kind==="compat"}><CompatClient {...p}/></Show>
    <Show when={p.kind==="graphql"}><GraphClient {...p}/></Show>
    <Show when={p.kind==="mqtt"}><MqttClient {...p}/></Show>
    <Show when={p.kind==="peer"}><PeerClient {...p}/></Show>
    <Show when={p.kind==="socket_io"}><SocketIO {...p}/></Show>
  </Suspense>
}
