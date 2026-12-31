// Standalone distribution, inside a private network namespace. Feed the real
// owner API a temporary cached release. No network check or install is needed.
import assert from "node:assert/strict"
import {execFileSync} from "node:child_process"
import {createHash} from "node:crypto"
import {mkdtemp, realpath, writeFile} from "node:fs/promises"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {launch,button,show,screenshot} from "./harness.mjs"

const exe=await realpath(process.env.EXE??"target/release/antigem-mock")
process.env.XDG_CONFIG_HOME=await mkdtemp(join(tmpdir(),"antigem-settings-"))
delete process.env.ANTIGEM_NO_UPDATE
delete process.env.CI
const cli=(...args)=>JSON.parse(execFileSync(exe,["update",...args],{encoding:"utf8"}))
const {target,current}=cli("auto","off")
await launch(async({open,command})=>{
  const p=await open()
  await show(p,"Settings")
  await button(p,"Enable notifications").waitFor()
  await screenshot(p,"updates")
  await button(p,"Enable notifications").click()
  await button(p,"Disable automatic updates").waitFor()
  assert.equal(cli("status").mode,"notify")
  await command("updates",{action:"on"},400)
  const key=createHash("sha256").update(exe).digest("hex").slice(0,16)
  const cache=join(process.env.XDG_CONFIG_HOME,"antigem-mock",`release-${target}-${current}-${key}.json`)
  const info={latest:"4294967295.0.0",installed:false,checked:Math.floor(Date.now()/1000),error:null}
  await writeFile(cache,JSON.stringify(info))
  await button(p,"Update settings").waitFor()
  await button(p,"Dismiss update").click()
  await button(p,"Update settings").waitFor({state:"hidden"})
  await writeFile(cache,JSON.stringify({...info,installed:true}))
  await p.getByText("Restart when ready.",{exact:true}).waitFor()
  await button(p,"Dismiss update").click()
  await button(p,"Disable automatic updates").click()
  await button(p,"Enable notifications").waitFor()
  assert.equal(cli("status").mode,"off")
  await button(p,"Lock").click()
  await button(p,"Connect").waitFor()
  if(process.env.SHOTS)await p.screenshot({path:process.env.SHOTS+"/welcome.jpg",quality:94})
})
console.log("Studio update notice, restart, owner restrictions, disable and persistence passed")
