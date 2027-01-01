import assert from "node:assert/strict"
import {once} from "node:events"
import {spawn,execFileSync} from "node:child_process"
import {createInterface} from "node:readline"
import {mkdtemp,rm} from "node:fs/promises"
import {join} from "node:path"
import {tmpdir} from "node:os"
import {launch,button,label} from "./harness.mjs"

const home=await mkdtemp(join(tmpdir(),"studio-sync-"))
const child=spawn("python3",["-B","checks/github_fixture.py",home],{stdio:["pipe","pipe","inherit"]})
const lines=createInterface(child.stdout),closed=once(child,"exit")
try{
  const [line]=await Promise.race([once(lines,"line"),closed.then(()=>{throw Error("fixture unavailable")})])
  const {profile}=JSON.parse(line)
  const root=await mkdtemp(join(home,"repo-"))
  await launch(async({open,command})=>{
    const p=await open()
    const click=name=>button(p,name).click()
    const text=v=>p.getByText(v,{exact:false}).first().waitFor()
    const owner=(action,args={})=>command("service-operators",{command:"owner",operation:{action,...args}})
    try{
      await label(p,"Template").selectOption("shop")
      await click("Use template")
      await text("Persistent shop ·")
      await click("Review changes")
      await text("Review complete")
      await click("Activate")
      await text("Service active at revision 1")
      await owner("git_init",{root:(await owner("git_status")).root})
      const q=await owner("git_plan",{options:{expected:1,seeds:true}})
      const {stage}=await owner("git_stage",{plan:q.plan,paths:q.paths.map(p=>p.path),message:"First inventory"})
      const saved=await owner("git_commit",{review:stage.review})
      await click("Git")
      await text("Account fixture")
      await label(p,"Destination branch").selectOption("main")
      await click("Select destination")
      await click("Fetch remote")
      await text("new branch · main")
      await click("Review push")
      await click("Cancel transfer")
      await click("Review push")
      await text("First inventory")
      await p.setViewportSize({width:320,height:900})
      assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
      await button(p,"Push commit").focus()
      await p.keyboard.press("Enter")
      await text("Confirmed push · main")
      assert.equal(execFileSync("/usr/bin/git",["--git-dir="+join(home,"shop.git"),"rev-parse","main"],{encoding:"utf8"}).trim(),saved.commit)
      await click("Fetch remote")
      await text("equal · main")
      await click("Disconnect and revoke")
      await text("Disconnected · Access revoked")
      assert.equal((await owner("git_status")).head,saved.commit)
      console.log("M62: Studio selected broker branch, fetched, cancelled, reviewed, pushed by keyboard, confirmed and revoked at 320 pixels")
    }catch(e){
      console.log((await p.locator("main").innerText()).slice(-750))
      throw e
    }
  },["--services","--service-git",root,"--github-broker",profile,"--service-storage","seeded"])
}finally{
  lines.close()
  child.stdin.end()
  await closed
  await rm(home,{force:true,recursive:true})
}
