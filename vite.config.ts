import { cpSync, existsSync } from "node:fs";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

/** The document reader's PDF.js reads its character maps, standard fonts, colour profiles and
 *  image decoders from /pdfjs. They are copied from the package into public/ (git-ignored), so
 *  they are served in development and bundled into the app: nothing comes from the network. */
function pdfjsAssets(): Plugin {
  return {
    name: "scout-pdfjs-assets",
    buildStart() {
      for (const dir of ["cmaps", "standard_fonts", "wasm", "iccs"]) {
        const to = `public/pdfjs/${dir}`;
        // Not the sandbox for scripts inside PDFs: the reader never runs them.
        if (!existsSync(to)) cpSync(`node_modules/pdfjs-dist/${dir}`, to, { recursive: true, filter: (src) => !/quickjs/i.test(src) });
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), pdfjsAssets()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "es2022",
    chunkSizeWarningLimit: 2000,
  },
});
