import { useEffect, useMemo, useRef, useState } from "react";

export interface MenuFile {
	path: string;
	type: string;
}

interface Snippet {
	label: string;
	hint: string;
	text: string;
	only?: "page" | "thanks";
}

const SOCIAL = ["facebook", "instagram", "tiktok", "youtube", "x", "telegram", "website"].map((k) => `{{#if ${k}}}<a href="{{${k}}}" target="_blank" rel="noopener">${k === "x" ? "X" : k[0]!.toUpperCase() + k.slice(1)}</a>{{/if}}`).join("\n");

/** The blocks people reach for most; each is plain template text they can then edit. */
const SNIPPETS: Snippet[] = [
	{ label: "Order form", hint: "Where customers order", text: "{{order_form}}", only: "page" },
	{ label: "Bundle list", hint: "Repeats for each bundle on sale", text: '{{#each products}}\n<div>\n\t<h3>{{name}}</h3>\n\t<p>{{price_text}}</p>\n\t<a href="#order" data-p50-choose="{{code}}">Order this</a>\n</div>\n{{/each}}' },
	{ label: "Show only if there is a value", hint: "{{#if …}} … {{/if}}", text: "{{#if phone}}\n\t\n{{/if}}" },
	{ label: "If … otherwise …", hint: "{{#if …}} … {{else}} … {{/if}}", text: "{{#if phone}}\n\t\n{{else}}\n\t\n{{/if}}" },
	{ label: "Call button", hint: "Tap to call the store’s phone", text: '{{#if phone}}<a href="{{call_link}}">Call {{phone}}</a>{{/if}}' },
	{ label: "WhatsApp button", hint: "Chat with the store", text: '{{#if whatsapp_link}}<a href="{{whatsapp_link}}" target="_blank" rel="noopener">Chat on WhatsApp</a>{{/if}}' },
	{ label: "WhatsApp group link", hint: "The group everyone can join", text: '{{#if whatsapp_group_link}}<a href="{{whatsapp_group_link}}" target="_blank" rel="noopener">Join our WhatsApp group</a>{{/if}}' },
	{ label: "Social links", hint: "Only the ones the store has set", text: SOCIAL },
	{ label: "Button that picks a bundle", hint: "Picks it in the form and scrolls there", text: '<a href="#order" data-p50-choose="jamb">Get the JAMB bundle</a>', only: "page" },
	{ label: "Link to the order form", hint: "Scrolls to #order", text: '<a href="#order">Order now</a>', only: "page" },
	{ label: "Picture from the book library", hint: "Covers and banners that ship with the server", text: '<img src="{{assets_url}}img/" alt="">' },
	{ label: "Back to the store", hint: "Takes the customer back to the page", text: '<a href="#top" data-p50-back>Order more books</a>', only: "thanks" },
	{ label: "Footer line", hint: "© year and store name", text: "&copy; {{year}} {{name}}" },
];

const COLOURS = [["--p50-primary", "Main colour"], ["--p50-primary-text", "Text on main"], ["--p50-accent", "Accent"], ["--p50-bg", "Page"], ["--p50-surface", "Cards"], ["--p50-text", "Text"], ["--p50-muted", "Quiet text"], ["--p50-radius", "Corner size"]];

const isImage = (f: MenuFile) => f.type.startsWith("image/");

/** What double-clicking in a template or a stylesheet offers: placeholders, common blocks and the theme's own files. */
export function InsertMenu({ x, y, up, height, mode, part, vars, items, files, onPick, onClose }: {
	x: number;
	y: number;
	/** open above the click (there isn't room below) */
	up?: boolean;
	/** height of the box the menu is placed in */
	height?: number;
	mode: "html" | "css";
	part: "page" | "thanks";
	vars: { name: string; help: string }[];
	items: { name: string; help: string }[];
	files: MenuFile[];
	onPick: (text: string) => void;
	onClose: () => void;
}) {
	const [q, setQ] = useState("");
	const box = useRef<HTMLDivElement>(null);
	useEffect(() => {
		const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && onClose();
		const esc = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), onClose());
		document.addEventListener("mousedown", away);
		document.addEventListener("keydown", esc, true);
		return () => {
			document.removeEventListener("mousedown", away);
			document.removeEventListener("keydown", esc, true);
		};
	}, [onClose]);

	const needle = q.trim().toLowerCase();
	const match = (...s: string[]) => !needle || s.some((v) => v.toLowerCase().includes(needle));
	const sections = useMemo(() => {
		const out: { title: string; rows: { label: string; hint?: string; text: string; mono?: boolean }[] }[] = [];
		if (mode === "html") {
			out.push({ title: "Common blocks", rows: SNIPPETS.filter((s) => (!s.only || s.only === part) && match(s.label, s.hint)).map((s) => ({ label: s.label, hint: s.hint, text: s.text })) });
			out.push({ title: "Placeholders", rows: vars.filter((v) => v.name !== "order_form" && (part === "thanks" || !v.name.startsWith("order_")) && match(v.name, v.help)).map((v) => ({ label: `{{${v.name}}}`, hint: v.help, text: `{{${v.name}}}`, mono: true })) });
			out.push({ title: "Inside a bundle loop", rows: items.filter((v) => match(v.name, v.help)).map((v) => ({ label: `{{${v.name}}}`, hint: v.help, text: `{{${v.name}}}`, mono: true })) });
			out.push({ title: "This theme’s files", rows: files.filter((f) => match(f.path)).map((f) => ({ label: f.path, hint: isImage(f) ? "Picture" : "File address", text: isImage(f) ? `<img src="{{theme_url}}${f.path}" alt="">` : `{{theme_url}}${f.path}`, mono: true })) });
		} else {
			out.push({ title: "This theme’s files", rows: files.filter((f) => match(f.path)).map((f) => ({ label: f.path, hint: "url(…)", text: `url({{theme_url}}${f.path})`, mono: true })) });
			out.push({ title: "Colours from the theme", rows: COLOURS.filter(([v, l]) => match(v, l!)).map(([v, l]) => ({ label: `var(${v})`, hint: l, text: `var(${v})`, mono: true })) });
		}
		return out.filter((s) => s.rows.length);
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [needle, mode, part, vars, items, files]);

	return (
		<div ref={box} className="absolute z-50 w-80 rounded-box border border-base-300 bg-base-100 shadow-lg" style={up ? { left: Math.max(0, x), bottom: Math.max(0, (height ?? 0) - y) + 8 } : { left: Math.max(0, x), top: y + 8 }} role="menu" aria-label="Insert">
			<div className="border-b border-base-300 p-2">
				<input autoFocus className="input input-sm w-full" placeholder={mode === "html" ? "Insert a placeholder or block…" : "Insert a file or colour…"} value={q} onChange={(e) => setQ(e.target.value)} />
			</div>
			<div className="max-h-80 overflow-y-auto p-1">
				{sections.map((s) => (
					<div key={s.title} className="pb-1">
						<p className="px-2 pt-2 pb-1 text-[11px] font-semibold text-base-content/60">{s.title}</p>
						{s.rows.map((r) => (
							<button key={s.title + r.label} type="button" role="menuitem" className="flex w-full flex-col items-start rounded-box px-2 py-1 text-left hover:bg-base-200" onClick={() => onPick(r.text)}>
								<span className={`text-xs font-semibold ${r.mono ? "font-mono" : ""}`}>{r.label}</span>
								{r.hint && <span className="text-[11px] text-base-content/60">{r.hint}</span>}
							</button>
						))}
					</div>
				))}
				{!sections.length && <p className="p-3 text-xs text-base-content/60">Nothing matches “{q}”.</p>}
			</div>
		</div>
	);
}
