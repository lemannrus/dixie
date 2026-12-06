import { defineConfig } from "vite";

// `npm run dev` proxies the core's WebSocket so the UI hot-reloads while the core runs.
export default defineConfig({
  server: {
    port: 5173,
    proxy: { "/ws": { target: "ws://127.0.0.1:7777", ws: true } },
  },
});
