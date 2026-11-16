import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import vike from "vike/plugin";
import { fileURLToPath, URL } from "node:url";
import { defineConfig } from "vite";

// The dashboard is a static app that talks only to the Deacons server
// (VITE_API_URL at build time; http://localhost:8090 in development).
export default defineConfig({
	plugins: [vike(), react(), tailwindcss()],
	resolve: {
		alias: {
			"@": fileURLToPath(new URL("./src", import.meta.url)),
			"@assets": fileURLToPath(new URL("./assets", import.meta.url)),
		},
	},
	server: { port: 3000 },
	build: { target: "es2022", sourcemap: true, reportCompressedSize: false },
});
