import {For} from "solid-js"

const paths={
 mcp:"M9 2v5m6-5v5M5 7h14v4a7 7 0 0 1-14 0V7zm7 11v4",
 files:"M7 3h8l5 5v11H7z M15 3v5h5 M4 7v15h12 M10 12h7 M10 15h5",
 tools:"M14 6a6 6 0 0 0-7.6 7.6L2.7 17.3a2.8 2.8 0 0 0 4 4l3.7-3.7A6 6 0 0 0 18 10l-4 4-4-4z",
 overview:"M3 3h7v10H3z M14 3h7v6h-7z M3 17h7v4H3z M14 13h7v8h-7z",
 requests:"M2 12h4l4-9 4 18 4-9h4",
 sessions:"M20 10c0 4-4 7-9 7l-6 3 1-4q-3-2-3-6c0-4 4-7 8-7s9 3 9 7z M8 10h6",
 project:"M3 6h7l2 3h9v11H3z M3 6V4h7l2 2h7",
 providers:"M9 4h6v5H9z M3 16h6v5H3z M15 16h6v5h-6z M12 9v4 M6 16v-3h12v3",
 models:"M12 2 2 7l10 5L22 7z M2 12l10 5 10-5 M2 17l10 5 10-5",
 keys:"M14 14a6.3 6.3 0 1 0-4-4L3 17v4h4v-3h3v-3z M16 7h.01",
 scenarios:"M7 3h10l4 9-4 9H7l-4-9z M10 9l5 3-5 3z",
 agents:"M6 7h12q3 0 3 3v7q0 3-3 3H6q-3 0-3-3v-7q0-3 3-3 M12 7V3 M10 3h4 M8 12v2 M16 12v2 M1 12v3 M23 12v3",
 runs:"M5 5a10 10 0 1 1-2 11 M5 1v5H1 M10 8l6 4-6 4z",
 settings:"M3 6h5m4 0h9M8 4h4v4H8z M3 18h12m4 0h2 M15 16h4v4h-4z M3 12h10m4 0h4 M13 10h4v4h-4z",
 lock:"M5 10h14v11H5z M8 10V7a4 4 0 0 1 8 0v3 M12 14v3",
 search:"M18 10A7.5 7.5 0 1 1 3 10a7.5 7.5 0 1 1 15 0 M16 16l5 5",
 plus:"M12 4v16 M4 12h16",close:"M5 5l14 14 M19 5 5 19",
 download:"M12 3v12 M7 10l5 5 5-5 M4 16v5h16v-5", upload:"M12 16V3 M6 9l6-6 6 6 M4 16v5h16v-5",
 right:"M9 5l7 7-7 7",left:"M15 5l-7 7 7 7",down:"M5 9l7 7 7-7",
 menu:"M3 5h18 M3 12h18 M3 19h18",
 arrow:"M4 12h16 M13 5l7 7-7 7",pause:"M8 5v14 M16 5v14",play:"M6 4l13 8-13 8z",
 stream:"M4 9v6 M8 5v14 M12 8v8 M16 3v18 M20 10v4",
 json:"M8 4Q5 4 5 7v2q0 3-3 3 3 0 3 3v2q0 3 3 3 M16 4q3 0 3 3v2q0 3 3 3-3 0-3 3v2q0 3-3 3",
 clock:"M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M12 6v6l4 2",
 alert:"M12 2 1 21h22z M12 9v5 M12 17h.01",check:"M4 12l5 5L20 6",
 copy:"M9 9h12v12H9z M15 6V3H3v12h3",
 eye:"M2 12Q12-3 22 12 12 27 2 12 M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
 shield:"M12 2l8 3v7q0 6-8 10-8-4-8-10V5z M8 12l3 3 5-6",
 reload:"M20 9A8.5 8.5 0 1 0 20 16 M20 3v6h-6",
 stop:"M6 6h12v12H6z",terminal:"M4 6l6 6-6 6 M12 18h8",
 box:"M12 2 3 7v10l9 5 9-5V7z M3 7l9 5 9-5 M12 12v10",
 grid:"M3 4h18v16H3z M10 4v16",bolt:"M14 2 4 14h7l-1 8 10-12h-7z",
 filter:"M3 5h18l-7 8v6l-4 2v-8z",
 edit:"M4 16 16 4l4 4L8 20H4z M14 6l4 4",trash:"M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7M14 10v7"
}
export type Glyph=keyof typeof paths
export function Icon(p:{name:Glyph;size?:number}){
  return <svg class="icon" width={p.size??17} height={p.size??17} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.7" aria-hidden="true"><path d={paths[p.name]}/></svg>
}
export function Gem(){
  return <svg width="34" height="34" viewBox="0 0 36 36" aria-hidden="true">
    <path fill="#7568ff" d="M2 12 10 3H26L34 12 18 34Z"/>
    <path fill="#aba9ff" d="M2 12 10 3 13 12 18 34Z"/>
    <path fill="#5548dc" d="M23 12 26 3 34 12 18 34Z"/>
    <path fill="#d0d3ff" d="M10 3H26L23 12H13Z"/>
    <path fill="#ffffff" d="M18 5 19.5 10.5 25 12 19.5 13.5 18 19 16.5 13.5 11 12 16.5 10.5Z"/>
  </svg>
}
export function Brand(){return <div class="brand"><Gem/><b>AntiGem</b><small>API MOCK</small></div>}
export function SignalArt(){
  return <svg viewBox="0 0 680 460" class="signal-art" aria-hidden="true">
    <defs>
      <linearGradient id="wave"><stop stop-color="#4944a9"/><stop offset="45%" stop-color="#9e91ff"/><stop offset="75%" stop-color="#a590ed"/><stop offset="100%" stop-color="#67d8e2"/></linearGradient>
    </defs>
    <g fill="none" stroke="url(#wave)" stroke-width="1.25">
    <For each={Array.from({length:42},(_,i)=>i)}>{i=>
      <path opacity={0.45+0.4*Math.cos(i/12)} d={`M-20 ${226+1.1*i} C110 ${222+4*i} 170 ${60+12*i} 290 ${228-2*i} S460 ${390-i*9} 710 ${175+i*3}`}/>
    }</For></g>
    <g stroke="#e0d9ff" stroke-width="1.5" fill="#6f5aff">
      <circle cx="290" cy="210" r="4"/><circle cx="290" cy="210" r="10" fill="none" opacity=".45"/>
    </g>
  </svg>
}
