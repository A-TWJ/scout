import { cpSync, existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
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
      // Copied again when the package changes, so an upgrade leaves nothing of the old one behind.
      const version: string = JSON.parse(readFileSync("node_modules/pdfjs-dist/package.json", "utf8")).version;
      const stamp = "public/pdfjs/version";
      if (existsSync(stamp) && readFileSync(stamp, "utf8") === version) return;
      rmSync("public/pdfjs", { recursive: true, force: true });
      for (const dir of ["cmaps", "standard_fonts", "wasm", "iccs"]) {
        // Not the sandbox for scripts inside PDFs: the reader never runs them.
        cpSync(`node_modules/pdfjs-dist/${dir}`, `public/pdfjs/${dir}`, { recursive: true, filter: (src) => !/quickjs/i.test(src) });
      }
      writeFileSync(stamp, version);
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
