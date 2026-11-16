import { useEffect, useState } from "react";
import { changed } from "./hooks";
import { Card, Field } from "./kit";

export interface Profile {
	display_name: string;
	phone: string;
	whatsapp_phone: string;
	whatsapp_message: string;
	email: string;
	address: string;
	tagline: string;
	about: string;
	links: Record<string, string>;
}

export const LINKS: [string, string, string][] = [
	["facebook", "Facebook", "https://facebook.com/yourpage"],
	["instagram", "Instagram", "https://instagram.com/yourpage"],
	["tiktok", "TikTok", "https://tiktok.com/@yourpage"],
	["youtube", "YouTube", "https://youtube.com/@yourchannel"],
	["x", "X (Twitter)", "https://x.com/yourpage"],
	["telegram", "Telegram", "https://t.me/yourchannel"],
	["website", "Website", "https://yoursite.com"],
];

interface FieldDef {
	key: string;
	label: string;
	hint?: string;
	placeholder?: string;
	/** The placeholders in a theme that print this field. */
	uses: string[];
	wide?: boolean;
	area?: boolean;
	type?: string;
	get: (p: Profile) => string;
	set: (p: Profile, v: string) => Profile;
}

const top = (k: keyof Profile) => ({ get: (p: Profile) => String(p[k] ?? ""), set: (p: Profile, v: string) => ({ ...p, [k]: v }) });

/** Every field a store can fill in, and the placeholders that print it. */
function fieldDefs(affiliatePhone?: string): FieldDef[] {
	return [
		{ key: "display_name", label: "Store name", hint: "Blank uses the affiliate’s name.", uses: ["name"], ...top("display_name") },
		{ key: "tagline", label: "Tagline", hint: "A short line under the name.", uses: ["tagline"], ...top("tagline") },
		{ key: "phone", label: "Phone number", hint: `Shown on the page and used for “Call”. ${affiliatePhone ? `Blank uses ${affiliatePhone}.` : ""}`, placeholder: "0803 123 4567", uses: ["phone", "call_link"], ...top("phone") },
		{ key: "whatsapp_phone", label: "WhatsApp number", hint: "Where customers chat with you. Blank uses the phone number.", placeholder: "0803 123 4567", uses: ["whatsapp_number", "whatsapp_link"], ...top("whatsapp_phone") },
		{ key: "whatsapp_message", label: "WhatsApp first message", hint: "What a customer’s chat starts with. Blank uses the office’s message.", placeholder: "Hello, I would like to order Prep50 books.", uses: ["whatsapp_link"], wide: true, ...top("whatsapp_message") },
		{ key: "email", label: "Email", type: "email", uses: ["email", "email_link"], ...top("email") },
		{ key: "address", label: "Address", uses: ["address"], ...top("address") },
		{ key: "about", label: "About the store", uses: ["about"], wide: true, area: true, ...top("about") },
		...LINKS.map<FieldDef>(([k, label, ph]) => ({ key: k, label, placeholder: ph, uses: [k], get: (p) => p.links[k] ?? "", set: (p, v) => ({ ...p, links: { ...p.links, [k]: v } }) })),
	];
}

/** The placeholders a theme’s template uses, e.g. {{phone}} or {{#if email}}. */
export function placeholdersIn(html: string): Set<string> {
	const out = new Set<string>();
	for (const m of html.matchAll(/\{\{\{?\s*(?:#if\s+|#each\s+|\/if\s*|else)?\s*([a-z_][a-z0-9_]*)/gi)) out.add(m[1]!);
	return out;
}

/** The placeholders a theme prints without an `{{#if …}}` guard: these look broken on the page when empty. */
export function requiredIn(html: string): Set<string> {
	const guarded = new Set<string>();
	for (const m of html.matchAll(/\{\{#if\s+([a-z_][a-z0-9_]*)/gi)) guarded.add(m[1]!);
	const out = new Set<string>();
	for (const k of placeholdersIn(html)) if (!guarded.has(k)) out.add(k);
	return out;
}

/** The details a store’s page shows. Only the fields the chosen theme prints are up front; the rest are tucked away. */
export function SiteProfileForm({ value, vars, onSave, busy, readOnly, affiliatePhone, theme }: { value: Profile; vars: Record<string, string>; onSave: (p: Profile) => void; busy: boolean; readOnly?: boolean; affiliatePhone?: string; theme?: { name: string; html: string } }) {
	const [p, setP] = useState<Profile>(value);
	useEffect(() => setP(value), [value]);
	const defs = fieldDefs(affiliatePhone);
	const wanted = theme ? placeholdersIn(theme.html) : undefined;
	const isUsed = (d: FieldDef) => !wanted || d.uses.some((u) => wanted.has(u));
	const needed = theme ? requiredIn(theme.html) : undefined;
	const emptyOnPage = (d: FieldDef) => !!needed && d.uses.some((u) => needed.has(u)) && d.uses.every((u) => !vars[u]);
	const input = (d: FieldDef) => {
		const warn = !readOnly && isUsed(d) && !!wanted && emptyOnPage(d) && !d.get(p);
		const common = { className: `${d.area ? "textarea" : "input"} ${d.area ? "textarea-sm" : "input-sm"} w-full${warn ? " input-warning" : ""}`, value: d.get(p), placeholder: d.placeholder, disabled: readOnly };
		return (
			<div key={d.key} className={d.wide ? "md:col-span-2" : undefined}>
				<Field label={d.label} hint={warn ? `The “${theme?.name}” theme shows this, but it’s empty.` : d.hint}>
					{d.area ? <textarea {...common} rows={3} onChange={(e) => setP(d.set(p, e.target.value))} /> : <input {...common} type={d.type} onChange={(e) => setP(d.set(p, e.target.value))} />}
				</Field>
			</div>
		);
	};
	const shown = defs.filter(isUsed);
	const rest = defs.filter((d) => !isUsed(d));
	const used = Object.entries(vars).filter(([k, v]) => v && !["assets_url", "year", "bundle_count"].includes(k) && !k.startsWith("price_") && !k.startsWith("name_") && k !== "cheapest_price_text");
	return (
		<Card
			title="Store details"
			subtitle={theme ? `What the “${theme.name}” theme shows on the store’s page.` : "What the store’s page shows."}
			actions={!readOnly && <button className="btn btn-primary btn-sm" disabled={busy || !changed(p, value)} onClick={() => onSave(p)}>{busy && <span className="loading loading-spinner loading-xs" />}Save details</button>}
		>
			<div className="grid gap-4 md:grid-cols-2">
				{shown.map(input)}
				{!shown.length && <p className="text-sm text-base-content/60 md:col-span-2">This theme doesn’t print any store details.</p>}
			</div>
			{rest.length > 0 && (
				<div className="collapse-arrow collapse mt-5 rounded-box border border-base-300">
					<input type="checkbox" aria-label="Show the fields this theme does not use" />
					<div className="collapse-title text-sm font-semibold">Other details ({rest.length}) — not used by this theme</div>
					<div className="collapse-content"><div className="grid gap-4 pt-1 md:grid-cols-2">{rest.map(input)}</div></div>
				</div>
			)}
			<div className="collapse-arrow collapse mt-3 rounded-box border border-base-300">
				<input type="checkbox" aria-label="Show what the store prints" />
				<div className="collapse-title text-sm font-semibold">What this store prints</div>
				<div className="collapse-content">
					<dl className="kv text-xs">
						{used.map(([k, v]) => (
							<div key={k} className="contents"><dt className="font-mono">{`{{${k}}}`}</dt><dd className="break-all">{v}</dd></div>
						))}
					</dl>
					<p className="mt-3 text-xs text-base-content/60">The WhatsApp group link is set once for every store, in Settings. Prices come from Bundles and prices.</p>
				</div>
			</div>
		</Card>
	);
}
