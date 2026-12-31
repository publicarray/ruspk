import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, loadEnv } from "vite";

export default defineConfig(({ mode }) => {
    const env = loadEnv(mode, process.cwd(), "");
    // Cloudflare Pages only has the UI. Without an address every API call would get index.html
    if (env.CF_PAGES && !env.VITE_API_URL) {
        throw new Error("Set VITE_API_URL to the address of a ruspk server, see README.md");
    }
    // the ruspk server that `npm run dev` forwards API calls to
    const target = env.RUSPK_URL || "http://127.0.0.1:8080";
    // these paths are pages for GET and API calls for POST
    const postOnly = { target, bypass: (req) => (req.method === "POST" ? undefined : "/index.html") };
    return {
        plugins: [react(), tailwindcss()],
        server: {
            port: 3000,
            proxy: {
                "/api": target,
                "/newconfirm": target,
                "/newreset": target,
                "/confirm": postOnly,
                "/login": postOnly,
                "/register": postOnly,
                "/reset": postOnly,
            },
        },
    };
});
