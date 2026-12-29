import {defineConfig} from "vite"
import solid from "vite-plugin-solid"

export default defineConfig({
  plugins: [solid(), {
    name: "audit-bundle",
    generateBundle(_, bundle) {
      const ids = Object.values(bundle).flatMap(chunk => chunk.type === "chunk" ? Object.keys(chunk.modules) : [])
      if (!ids.some(id => id.includes("/solid-js/")) ||
          ids.some(id => /\/(react|react-dom|preact|react-reconciler|react-is)\//i.test(id))) {
        this.error("The bundle must use only the approved Solid runtime")
      }
    }
  }],
  build: {
    modulePreload: false,
    cssCodeSplit: false,
    rollupOptions: {output: {entryFileNames: "studio.js", chunkFileNames: "view-[name].js", assetFileNames: "studio.[ext]"}}
  }
})
