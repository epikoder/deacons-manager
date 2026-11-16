import { useEffect, useMemo, useRef, useState } from "react";
import { apiBase } from "@/api/client";
import { STATES } from "./states";

export interface Theme {
	id: number;
	key: string;
	name: string;
	description: string;
	tokens: Record<string, string>;
	html: string;
	css: string;
	font_url: string;
	thanks_html: string;
	thanks_css: string;
	builtin: boolean;
	is_default: boolean;
	sites: number;
}

const themeData = (theme: Partial<Theme>) => ({ key: theme.key ?? "preview", tokens: theme.tokens ?? {}, html: theme.html ?? "", css: theme.css ?? "", font_url: theme.font_url ?? "", thanks_html: theme.thanks_html ?? "", thanks_css: theme.thanks_css ?? "" });

/** A store as its page is built (`/…/preview`), or the sample below. */
export interface SiteSnapshot {
	slug: string;
	name: string;
	status: string;
	vars: Record<string, string>;
	products: { code: string; name: string; exam: string; books: number; price: number; price_text: string }[];
	[k: string]: unknown;
}

const n = (x: number) => "₦" + new Intl.NumberFormat("en-NG").format(x);

/** Made-up details, so a theme can be judged before it belongs to a store. */
export function sampleSite(theme: Partial<Theme>): SiteSnapshot {
	const base = apiBase();
	const products = [
		{ code: "jamb", name: "JAMB Bundle", exam: "jamb", books: 4, price: 17500 },
		{ code: "waec", name: "WAEC Bundle", exam: "waec", books: 7, price: 22000 },
		{ code: "both", name: "JAMB & WAEC Bundle", exam: "both", books: 11, price: 33000 },
	].map((p) => ({ ...p, price_text: n(p.price) }));
	return {
		v: 2,
		slug: "sample",
		name: "Sample Books",
		status: "active",
		contact: { phone: "08031234567", whatsapp: "2348031234567", group_link: "https://chat.whatsapp.com/sample", message: "Hello" },
		vars: {
			name: "Sample Books", tagline: "Books that get you through JAMB", about: "We have helped thousands of students prepare with Prep50 past questions.", phone: "08031234567", call_link: "tel:08031234567",
			whatsapp_number: "2348031234567", whatsapp_link: "https://wa.me/2348031234567", whatsapp_group_link: "https://chat.whatsapp.com/sample", email: "hello@example.com", email_link: "mailto:hello@example.com",
			address: "12 Market Road, Onitsha", facebook: "https://facebook.com/sample", instagram: "https://instagram.com/sample", tiktok: "", youtube: "", x: "", telegram: "", website: "",
			year: String(new Date().getFullYear()), assets_url: `${base}/public/assets/`, bundle_count: "3", cheapest_price_text: n(17500),
			price_jamb: n(17500), price_waec: n(22000), price_both: n(33000), name_jamb: "JAMB Bundle", name_waec: "WAEC Bundle", name_both: "JAMB & WAEC Bundle",
			price_both_separately: n(39500), price_both_saving: n(6500),
		},
		theme: themeData(theme),
		pixel_id: "",
		products,
		states: STATES,
		order_url: "",
		hit_url: "",
	} as SiteSnapshot;
}

/** Previews run in an isolated frame (no access to the dashboard). Browsers refuse to let an isolated
 * frame reach a server on localhost, so while developing locally the frame is given the page's origin. */
const sandbox = () => (/^https?:\/\/(localhost|127\.|\[::1\])/.test(apiBase()) ? "allow-scripts allow-same-origin allow-popups" : "allow-scripts allow-popups");

/** The page document a preview frame shows: the real storefront script drawing a theme. */
function srcdoc(site: object, view: string): string {
	const base = apiBase();
	const json = JSON.stringify(site).replace(/</g, "\\u003c");
	return `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>html,body{margin:0;background:#fff}</style></head><body><div id="prep50-store"></div><script src="${base}/public/assets/store.js"></script><script>Prep50Store.mount(document.getElementById("prep50-store"),${json},{css:"${base}/public/assets/store.css",preview:true,view:"${view}"});</script></body></html>`;
}

/** A theme drawn with a store's details. `thumb` is a small, non-interactive picture of the top of the page. */
export function ThemeFrame({ site, theme, thumb, height = 560, view = "page" }: { site?: SiteSnapshot; theme: Partial<Theme>; thumb?: boolean; height?: number; view?: "page" | "thanks" }) {
	const box = useRef<HTMLDivElement>(null);
	const [width, setWidth] = useState(300);
	useEffect(() => {
		if (!thumb || !box.current) return;
		const ro = new ResizeObserver(([e]) => setWidth(e!.contentRect.width));
		ro.observe(box.current);
		return () => ro.disconnect();
	}, [thumb]);
	const doc = useMemo(() => {
		const s = site ?? sampleSite(theme);
		// A saved theme's own files are served by the server, whichever store is being drawn.
		const vars = theme.id ? { ...s.vars, theme_url: `${apiBase()}/public/assets/themes/${theme.id}/` } : s.vars;
		return srcdoc({ ...s, vars, theme: themeData(theme) }, view);
	}, [site, theme.id, theme.html, theme.css, theme.tokens, theme.font_url, theme.key, theme.thanks_html, theme.thanks_css, view]);
	if (thumb) {
		const virtual = 1100;
		const scale = width / virtual;
		return (
			<div ref={box} className="overflow-hidden rounded-box border border-base-300 bg-white" style={{ height }}>
				<iframe title={`${theme.name ?? "Theme"} preview`} sandbox={sandbox()} srcDoc={doc} tabIndex={-1} style={{ width: virtual, height: height / scale, border: 0, transform: `scale(${scale})`, transformOrigin: "0 0", pointerEvents: "none" }} />
			</div>
		);
	}
	return <iframe title={`${theme.name ?? "Theme"} preview`} sandbox={sandbox()} srcDoc={doc} className="w-full rounded-box border border-base-300 bg-white" style={{ height }} />;
}
