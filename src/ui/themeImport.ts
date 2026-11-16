// Reads a theme from a .zip (or a single .html page) on the person's computer and turns it into what the
// theme editor holds: the template, its CSS, an optional thank-you page and the files it uses. Nothing is
// sent anywhere here; the editor shows the result and only saves when the person presses Save.
//
// A theme folder looks like a small WordPress theme:
//   index.html            the page (theme.html or store.html also work); {{placeholders}} are kept
//   style.css             its styles (every stylesheet the page links to is combined)
//   thanks.html           optional: shown after an order (thank-you.html works too), with thanks.css
//   theme.json            optional: { "name", "key", "description", "font_url", "tokens" }
//   anything else         pictures, fonts and PDFs; links to them are rewritten to {{theme_url}}path

import { strFromU8, unzipSync } from "fflate";

export interface ThemeFile {
	path: string;
	bytes: Uint8Array<ArrayBuffer>;
	type: string;
}

export interface ImportedTheme {
	name: string;
	key: string;
	description: string;
	font_url: string;
	html: string;
	css: string;
	thanks_html: string;
	thanks_css: string;
	tokens?: Record<string, string>;
	files: ThemeFile[];
	notes: string[];
}

export const FILE_TYPES: Record<string, string> = {
	png: "image/png",
	jpg: "image/jpeg",
	jpeg: "image/jpeg",
	gif: "image/gif",
	webp: "image/webp",
	avif: "image/avif",
	ico: "image/x-icon",
	woff: "font/woff",
	woff2: "font/woff2",
	ttf: "font/ttf",
	otf: "font/otf",
	pdf: "application/pdf",
};
export const FILE_MAX = 2 * 1024 * 1024;
export const FILES_TOTAL = 12 * 1024 * 1024;
export const FILES_COUNT = 60;

const extOf = (p: string) => (p.includes(".") ? p.slice(p.lastIndexOf(".") + 1).toLowerCase() : "");
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").replace(/^[^a-z]+/, "").slice(0, 39);
export const cleanPath = (p: string) => p.replace(/\s+/g, "-").replace(/[^A-Za-z0-9._/-]/g, "").replace(/^[^A-Za-z0-9]+/, "").replace(/\/{2,}/g, "/").slice(0, 119);

/** `base` is the folder of the file that holds the reference; returns the path inside the theme folder. */
function resolve(base: string, ref: string): string {
	let r = ref.split("#")[0]!.split("?")[0]!.trim();
	try { r = decodeURIComponent(r); } catch { /* leave as written */ }
	const parts = r.startsWith("/") ? [] : base ? base.split("/") : [];
	for (const seg of r.split("/")) {
		if (seg === "" || seg === ".") continue;
		if (seg === "..") parts.pop();
		else parts.push(seg);
	}
	return parts.join("/");
}

const isLocal = (ref: string) => ref !== "" && !/^(#|[a-z][a-z0-9+.-]*:|\/\/|\{\{)/i.test(ref.trim());

interface Ctx {
	/** the theme folder's files by exact path, and by lower-case path */
	assets: Map<string, string>;
	lower: Map<string, string>;
	missing: Set<string>;
	fonts: string[];
	notes: string[];
}

/** Where a reference inside `base` now lives, or null when it isn't one of the theme's files. */
function target(ctx: Ctx, base: string, ref: string): string | null {
	if (!isLocal(ref)) return null;
	const p = resolve(base, ref);
	const hit = ctx.assets.get(p) ?? ctx.lower.get(p.toLowerCase());
	if (hit) return hit;
	ctx.missing.add(ref.trim());
	return null;
}

function rewriteUrls(text: string, base: string, ctx: Ctx): string {
	return text.replace(/url\(\s*(['"]?)([^'")]+?)\1\s*\)/gi, (m, q: string, ref: string) => {
		const t = target(ctx, base, ref);
		return t ? `url(${q}{{theme_url}}${t}${q})` : m;
	});
}

/** Selectors for the page itself (html, body, :root) become the theme's own wrapper, since the page lives in a shadow root. */
function mapSelectors(css: string): string {
	let out = "";
	let buf = "";
	for (const ch of css) {
		if (ch === "{") {
			out += buf.trim().startsWith("@") ? buf : fixSelector(buf);
			out += ch;
			buf = "";
		} else if (ch === "}" || ch === ";") {
			out += buf + ch;
			buf = "";
		} else buf += ch;
	}
	return out + buf;
}
function fixSelector(sel: string): string {
	const lead = /^\s*/.exec(sel)![0];
	const parts = sel.trim().split(",").map((p) => {
		let s = p.trim().replace(/:root\b/g, ".p50");
		s = s.replace(/^html\s+body\b/i, ".p50").replace(/^(html|body)(?![\w-])/i, ".p50");
		return s;
	});
	return lead + parts.join(", ") + " ";
}

function processCss(css: string, base: string, ctx: Ctx): string {
	let out = css.replace(/@import\s+(?:url\()?\s*['"]?([^'")\s;]+)['"]?\s*\)?[^;]*;/gi, (m, href: string) => {
		if (/^https:\/\/fonts\.googleapis\.com\//.test(href)) ctx.fonts.push(href);
		else ctx.notes.push(`Removed ${m.trim().slice(0, 60)}: a theme can't import other stylesheets (they are combined instead).`);
		return "";
	});
	// Placeholders already in the CSS ({{theme_url}}…) are set aside while the selectors are mapped, so their braces aren't read as rules.
	const keep: string[] = [];
	out = out.replace(/\{\{[^}]*\}\}/g, (m) => `\u0001${keep.push(m) - 1}\u0002`);
	out = rewriteUrls(mapSelectors(out), base, ctx);
	return out.replace(/\u0001(\d+)\u0002/g, (_m, i: string) => keep[Number(i)]!).trim();
}

const attrOf = (tag: string, name: string) => new RegExp(`\\b${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, "i").exec(tag)?.slice(1).find((v) => v !== undefined);

interface Page {
	html: string;
	css: string;
	title: string;
}

/** Cleans one HTML page: keeps the body, pulls out its styles, drops what a theme can't hold, rewrites file links. */
function processHtml(src: string, base: string, ctx: Ctx, readCss: (path: string) => string | undefined): Page {
	let h = src.replace(/<!--(?!\s*\{)[\s\S]*?-->/g, "");
	const title = /<title[^>]*>([\s\S]*?)<\/title>/i.exec(h)?.[1]?.trim() ?? "";
	const sheets: string[] = [];
	// Linked stylesheets (in order) and fonts.
	for (const tag of h.match(/<link\b[^>]*>/gi) ?? []) {
		const href = attrOf(tag, "href") ?? "";
		if (/rel\s*=\s*["']?stylesheet/i.test(tag) || /\.css(\?|#|$)/i.test(href)) {
			if (/^https:\/\/fonts\.googleapis\.com\//.test(href)) ctx.fonts.push(href.replace(/&amp;/g, "&"));
			else if (isLocal(href)) {
				const p = resolve(base, href);
				const css = readCss(p);
				if (css === undefined) ctx.notes.push(`The stylesheet ${href} isn't in the zip.`);
				else sheets.push(processCss(css, p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "", ctx));
			} else if (href) ctx.notes.push(`Removed the stylesheet ${href}: only fonts.googleapis.com styles can be linked.`);
		}
	}
	for (const m of h.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)) sheets.push(processCss(m[1]!, base, ctx));
	const gone: Record<string, number> = {};
	const drop = (re: RegExp, what: string) => { h = h.replace(re, () => { gone[what] = (gone[what] ?? 0) + 1; return ""; }); };
	drop(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "script");
	drop(/<(iframe|object|embed|applet|frameset|frame)\b[^>]*>[\s\S]*?<\/\1>/gi, "frame or embed");
	drop(/<(iframe|object|embed|applet|frame)\b[^>]*\/?>/gi, "frame or embed");
	drop(/<form\b[^>]*>[\s\S]*?<\/form>/gi, "form");
	drop(/<(input|textarea|select)\b[^>]*>(?:[\s\S]*?<\/\1>)?/gi, "form field");
	const bodyInner = /<body\b[^>]*>([\s\S]*)<\/body>/i.exec(h)?.[1];
	if (bodyInner !== undefined) h = bodyInner;
	else h = h.replace(/<!doctype[^>]*>/gi, "").replace(/<\/?html\b[^>]*>/gi, "").replace(/<head\b[^>]*>[\s\S]*?<\/head>/gi, "").replace(/<\/?body\b[^>]*>/gi, "");
	h = h.replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "").replace(/<link\b[^>]*>/gi, "").replace(/<meta\b[^>]*>/gi, "").replace(/<base\b[^>]*>/gi, "").replace(/<title\b[^>]*>[\s\S]*?<\/title>/gi, "");
	h = h.replace(/\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, () => { gone["event handler"] = (gone["event handler"] ?? 0) + 1; return ""; });
	h = h.replace(/\b(href|src)\s*=\s*(["'])\s*(?:javascript|vbscript)\s*:[^"']*\2/gi, () => { gone["code link"] = (gone["code link"] ?? 0) + 1; return 'href="#"'; }).replace(/\s+srcdoc\s*=\s*(?:"[^"]*"|'[^']*')/gi, "");
	for (const [what, n] of Object.entries(gone)) ctx.notes.push(`Removed ${n} ${what}${n === 1 ? "" : "s"}: themes can't run code${what === "form" || what === "form field" ? "; orders go through {{order_form}}" : ""}.`);
	// Links to the theme's own files.
	h = h.replace(/\b(src|href|poster|data-src)\s*=\s*(["'])(.*?)\2/gis, (m, a: string, q: string, ref: string) => {
		const t = target(ctx, base, ref);
		return t ? `${a}=${q}{{theme_url}}${t}${q}` : m;
	});
	h = h.replace(/\b(srcset|data-srcset)\s*=\s*(["'])(.*?)\2/gis, (_m, a: string, q: string, list: string) => {
		const mapped = list.split(",").map((it) => {
			const [ref, ...rest] = it.trim().split(/\s+/);
			const t = ref ? target(ctx, base, ref) : null;
			return [t ? `{{theme_url}}${t}` : ref, ...rest].join(" ");
		});
		return `${a}=${q}${mapped.join(", ")}${q}`;
	});
	h = rewriteUrls(h, base, ctx);
	return { html: h.replace(/\n{3,}/g, "\n\n").trim() + "\n", css: sheets.filter(Boolean).join("\n\n"), title };
}

/** Strips a folder that holds everything (a zip made by zipping the theme folder itself). */
function stripRoot(files: Record<string, Uint8Array>): Record<string, Uint8Array> {
	const names = Object.keys(files);
	const first = names[0]?.split("/")[0];
	if (names.length > 1 && first && names.every((n) => n.startsWith(first + "/"))) {
		return Object.fromEntries(names.map((n) => [n.slice(first.length + 1), files[n]!]));
	}
	return files;
}

const MAIN = ["index.html", "theme.html", "store.html", "home.html", "landing.html", "page.html"];
const THANKS = ["thanks.html", "thank-you.html", "thankyou.html", "thank_you.html", "thanks-page.html"];

export async function readThemeFile(file: File): Promise<ImportedTheme> {
	const buf = new Uint8Array(await file.arrayBuffer());
	const lowerName = file.name.toLowerCase();
	let entries: Record<string, Uint8Array>;
	if (lowerName.endsWith(".html") || lowerName.endsWith(".htm")) {
		entries = { "index.html": buf };
	} else if (lowerName.endsWith(".zip")) {
		try {
			entries = unzipSync(buf, { filter: (f) => !f.name.endsWith("/") && !/(^|\/)(__MACOSX|\.DS_Store|\.git)(\/|$)/.test(f.name) && !f.name.split("/").pop()!.startsWith("._") });
		} catch {
			throw new Error("That zip couldn't be opened.");
		}
		entries = stripRoot(entries);
	} else {
		throw new Error("Choose a .zip theme folder or a single .html page.");
	}
	const names = Object.keys(entries);
	const find = (wanted: string[]) => names.find((n) => wanted.includes(n.toLowerCase())) ?? names.find((n) => wanted.includes(n.toLowerCase().split("/").pop()!));
	const text = (p: string) => strFromU8(entries[p]!);

	const notes: string[] = [];
	let meta: Partial<ImportedTheme> & { tokens?: Record<string, string> } = {};
	const jsonName = names.find((n) => n.toLowerCase() === "theme.json");
	if (jsonName) {
		try { meta = JSON.parse(text(jsonName)) as typeof meta; } catch { notes.push("theme.json couldn't be read, so it was ignored."); }
	}

	// The theme's own files.
	const files: ThemeFile[] = [];
	const assets = new Map<string, string>();
	const lower = new Map<string, string>();
	let total = 0;
	for (const n of names.sort()) {
		const type = FILE_TYPES[extOf(n)];
		if (!type) continue;
		const bytes = entries[n]!;
		if (bytes.length > FILE_MAX) { notes.push(`Skipped ${n}: files can be 2 MB at most.`); continue; }
		if (files.length >= FILES_COUNT || total + bytes.length > FILES_TOTAL) { notes.push(`Skipped ${n}: a theme can hold 60 files and 12 MB in all.`); continue; }
		let path = cleanPath(n);
		if (!path || path.includes("..")) { notes.push(`Skipped ${n}: the file name isn't usable.`); continue; }
		for (let i = 2; [...assets.values()].includes(path); i++) path = path.replace(/(\.[^.]+)$/, `-${i}$1`);
		assets.set(n, path);
		lower.set(n.toLowerCase(), path);
		total += bytes.length;
		files.push({ path, bytes: new Uint8Array(bytes.slice().buffer as ArrayBuffer), type });
	}

	const ctx: Ctx = { assets, lower, missing: new Set(), fonts: [], notes };
	const readCss = (p: string) => (entries[p] ? text(p) : names.find((n) => n.toLowerCase() === p.toLowerCase()) ? text(names.find((n) => n.toLowerCase() === p.toLowerCase())!) : undefined);
	const dirOf = (p: string) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "");

	const mainPath = find(MAIN) ?? names.find((n) => /\.html?$/i.test(n) && !THANKS.includes(n.toLowerCase().split("/").pop()!));
	if (!mainPath) throw new Error("There's no HTML page in it. Add an index.html.");
	const main = processHtml(text(mainPath), dirOf(mainPath), ctx, readCss);
	let css = main.css;
	if (!css) {
		// No stylesheet linked from the page: use the ones that sit beside it (style.css, theme.css…), then any other.
		const loose = names.filter((n) => /\.css$/i.test(n) && !/thank/i.test(n)).sort();
		css = loose.map((n) => processCss(text(n), dirOf(n), ctx)).join("\n\n");
	}

	let thanksHtml = "";
	let thanksCss = "";
	const thanksPath = find(THANKS);
	if (thanksPath) {
		const t = processHtml(text(thanksPath), dirOf(thanksPath), ctx, readCss);
		thanksHtml = t.html.replace(/\{\{\s*order_form\s*\}\}/g, "");
		thanksCss = t.css;
		if (!thanksCss) {
			const loose = names.filter((n) => /\.css$/i.test(n) && /thank/i.test(n)).sort();
			thanksCss = loose.map((n) => processCss(text(n), dirOf(n), ctx)).join("\n\n");
		}
	}

	let html = main.html;
	if (!/\{\{\s*order_form\s*\}\}/.test(html)) {
		html += '\n<section id="order">\n\t{{order_form}}\n</section>\n';
		notes.push("The page had no place for the order form, so {{order_form}} was added at the end. Move it where the form should appear.");
	}
	if (ctx.missing.size) notes.push(`Not found in the theme, left as written: ${[...ctx.missing].slice(0, 6).join(", ")}${ctx.missing.size > 6 ? "…" : ""}.`);
	if (!/\{\{\s*[a-z#/]/i.test(main.html)) notes.push("The page has no placeholders yet (such as {{name}} or {{phone}}), so every store would show the same text. Double-click in the template to add them.");
	if (html.length > 80_000 || css.length > 80_000) notes.push("The template or the CSS is over 80 KB, which is more than a theme can hold. Trim it before saving.");

	const baseName = file.name.replace(/\.(zip|html?)$/i, "");
	const name = (meta.name || main.title || baseName).toString().slice(0, 80);
	return {
		name,
		key: slug(String(meta.key || baseName || name)) || "imported",
		description: String(meta.description ?? ""),
		font_url: String(meta.font_url || ctx.fonts[0] || ""),
		html,
		css,
		thanks_html: thanksHtml,
		thanks_css: thanksCss,
		tokens: meta.tokens,
		files,
		notes,
	};
}

/** A file as a data: address, so an imported theme can be previewed before its files are saved. */
export function dataUrl(f: ThemeFile): string {
	let bin = "";
	for (let i = 0; i < f.bytes.length; i += 0x8000) bin += String.fromCharCode(...f.bytes.subarray(i, i + 0x8000));
	return `data:${f.type};base64,${btoa(bin)}`;
}

/** Puts data: addresses in place of {{theme_url}}path for files that aren't saved yet (preview only). */
export function inlineFiles(text: string, pending: ThemeFile[]): string {
	if (!pending.length) return text;
	const by = new Map(pending.map((f) => [f.path, f]));
	const cache = new Map<string, string>();
	return text.replace(/\{\{\s*theme_url\s*\}\}([A-Za-z0-9._/-]+)/g, (m, p: string) => {
		const f = by.get(p);
		if (!f) return m;
		if (!cache.has(p)) cache.set(p, dataUrl(f));
		return cache.get(p)!;
	});
}
