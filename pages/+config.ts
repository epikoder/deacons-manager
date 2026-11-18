import vikeReact from "vike-react/config";
import type { Config } from "vike/types";

// A static single-page app: it renders in the browser and talks only to the
// Deacons server, so there is nothing to render on a server.
export default {
	extends: vikeReact,
	ssr: false,
	prerender: { enable: true },
	title: "Deacons Publishers",
	description:
		"Deacons Publishers back office: orders, agents, stock, affiliates.",
} satisfies Config;
