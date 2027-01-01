import assert from "node:assert/strict"
import {mkdtemp,readFile,rm} from "node:fs/promises"
import {join} from "node:path"
import {tmpdir} from "node:os"
import {launch,button,label} from "./harness.mjs"

const home=await mkdtemp(join(tmpdir(),"studio-git-"))
try{
  const root=await mkdtemp(join(home,"repo-")),slots=await mkdtemp(join(home,"slots-"))
  await launch(async({open})=>{
    const p=await open()
    const click=name=>button(p,name).click()
    const field=name=>label(p,name)
    const text=v=>p.getByText(v,{exact:false}).first().waitFor()
    try{
      await field("Template").selectOption("shop")
      await click("Use template")
      await text("Persistent shop ·")
      await click("Review changes")
      await text("Review complete")
      await click("Activate")
      await text("Service active at revision 1")
      await click("Git")
      await click("Initialize repository")
      await text("No commits yet")
      await field("Include reviewed synthetic seeds").check()
      await click("Compare export")
      await text("Seeds included")
      await field("Filter changes").fill("design/services/shop")
      await click("After")
      await text("SHA-256")
      await field("design/services/shop.json").check()
      await field("Commit message").fill("Review shop design")
      await click("Stage selected")
      await text("Stage every change")
      await click("Select all changes")
      await click("Stage selected")
      await button(p,"Commit reviewed tree").waitFor()
      await field("Commit message").fill("Changed")
      assert(await button(p,"Commit reviewed tree").isDisabled())
      await field("Commit message").fill("Review shop design")
      await p.setViewportSize({width:320,height:900})
      assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
      await button(p,"Commit reviewed tree").focus()
      await p.keyboard.press("Enter")
      await text("Committed locally")
      await field("New slot").fill("backup")
      await click("Restore copy")
      await text("Restored a separate copy")
      const saved=await readFile(join(slots,"backup/services/shop.json"),"utf8")
      assert.deepEqual(JSON.parse(saved),JSON.parse(await readFile(join(root,"design/services/shop.json"),"utf8")))
      await field("New branch").fill("testing")
      await click("Create branch")
      await text("Branch selected")
      assert.equal((await readFile(join(root,".git/HEAD"),"utf8")).trim(),"ref: refs/heads/testing")
      await click("Compare export")
      await text("This design matches")
      await click("Discard plan")
      await text("Staging cleared")
      assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth))
      console.log("M61: Studio root, private stage, reviewed keyboard commit, restore, branch, clean re-export and 320-pixel view passed")
    } catch(e){
      console.log((await p.locator("main").innerText()).slice(-780))
      throw e
    }
  },["--services","--service-git",root,"--service-root",slots,"--service-storage","seeded"])
}finally{await rm(home,{force:true,recursive:true})}
