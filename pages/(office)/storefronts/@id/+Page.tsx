import { useEffect, useState } from "react";
import { del, get, post, put } from "@/api/client";
import { useCan } from "@/api/session";
import { confirmAction } from "@/ui/confirm";
import { naira } from "@/ui/format";
import { changed, useQuery, useTitle, useRouteId } from "@/ui/hooks";
import { Card, Field, PageHeader } from "@/ui/kit";
import { DailyChart, DomainLine, HealthBadge, conversion, type SitePerf } from "@/ui/siteHealth";
import { DnsBadge, DnsInstructions, MODES, ModeBadge, type DomainInfo, type Edge } from "@/ui/domains";
import { SiteProfileForm, type Profile } from "@/ui/siteProfile";
import { ThemePicker } from "@/ui/themePicker";
import type { SiteSnapshot, Theme } from "@/ui/themeFrame";
import { fail, toast } from "@/ui/toast";

interface Site {
	affiliate_id: string; slug: string; name: string; status: string; phone: string; theme_id: number | null; pixel_id: string; notes: string; domains: string[]; profile: Profile; vars: Record<string, string>;
	prices: { product_id: number; code: string; name: string; books: number; default: number; markup: number; price: number }[];
	published_at: string | null; pending: boolean; url: string; embed: string;
	domain_modes?: Record<string, "stub" | "hosted">; edge?: Edge;
}

export default function StorePage() {
	const id = useRouteId();
	const write = useCan()("storefronts", true);
	const q = useQuery(() => get<Site>(`/api/storefront/sites/${id}`), [id]);
	const themes = useQuery(() => get<Theme[]>("/api/storefront/themes"), []);
	const perf = useQuery(() => get<{ site: SitePerf; daily: { day: string; views: number; orders: number }[]; days: number }>(`/api/storefront/sites/${id}/performance?days=30`), [id]);
	const preview = useQuery(() => get<SiteSnapshot>(`/api/storefront/sites/${id}/preview`), [id, q.data?.theme_id]);
	const [f, setF] = useState({ theme_id: 0, pixel_id: "", notes: "", status: "active" });
	const [markups, setMarkups] = useState<Record<number, number>>({});
	const [host, setHost] = useState("");
	const [newMode, setNewMode] = useState<"hosted" | "stub">("hosted");
	const dom = useQuery(() => get<{ domains: DomainInfo[]; edge: Edge }>(`/api/storefront/sites/${id}/domains/status`), [id, q.data?.domains.join(",") ?? "", q.data ? JSON.stringify(q.data.domain_modes) : ""]);
	const [busy, setBusy] = useState(false);
	const s = q.data;
	useTitle(s?.name ?? "Store");
	useEffect(() => {
		if (s) {
			setF({ theme_id: s.theme_id ?? themes.data?.find((t) => t.is_default)?.id ?? 0, pixel_id: s.pixel_id, notes: s.notes, status: s.status });
			setMarkups(Object.fromEntries(s.prices.map((p) => [p.product_id, p.markup])));
		}
	}, [s, themes.data]);
	if (!s) return <div className="skeleton h-64 w-full" />;
	const settingsDirty = changed({ pixel_id: f.pixel_id, notes: f.notes, status: f.status }, { pixel_id: s.pixel_id, notes: s.notes, status: s.status });
	const pricesDirty = changed(s.prices.map((p) => markups[p.product_id] ?? 0), s.prices.map((p) => p.markup));

	const run = async (fn: () => Promise<unknown>, done: string) => {
		setBusy(true);
		try { await fn(); toast.success(done); q.reload(); } catch (e) { fail(e); } finally { setBusy(false); }
	};

	return (
		<>
			<a href="/storefronts" className="btn btn-ghost btn-sm w-fit -ml-2">← Storefronts</a>
			<PageHeader title={s.name} actions={<><a className="btn btn-sm" href={`/affiliates/${s.affiliate_id}`}>Affiliate</a>{write && <button className="btn btn-primary btn-sm" disabled={busy || !s.pending} title={s.pending ? undefined : "Nothing has changed since the last publish"} onClick={async () => (await confirmAction({ title: `Publish ${s.name}’s store?`, message: "Visitors see the new prices, theme and contact details within a minute.", confirmText: "Publish" })) && run(() => post(`/api/storefront/sites/${id}/publish`, { force: true }), "Store published")}>Publish{s.pending && s.published_at ? " changes" : ""}</button>}</>}>
				{s.slug} · {s.published_at ? `published ${new Date(s.published_at).toLocaleString("en-NG")}` : "never published"}{s.pending && " · changes waiting"}
			</PageHeader>

			<Card
				title="Website status"
				subtitle="Checked by the server every 15 minutes. Page loads are counted by the storefront on their site."
				actions={perf.data && <HealthBadge health={perf.data.site.health} />}
			>
				{perf.data ? (
					<div className="flex flex-col gap-5">
						<div className="grid gap-4 sm:grid-cols-4">
							{[["Page loads", String(perf.data.site.views)], ["Orders", String(perf.data.site.orders)], ["Orders per load", conversion(perf.data.site.conversion)], ["Delivered", String(perf.data.site.delivered)]].map(([l, v]) => (
								<div key={l}><p className="text-xs text-base-content/60">{l} · 30 days</p><p className="disp text-3xl">{v}</p></div>
							))}
						</div>
						<DailyChart daily={perf.data.daily} />
						<ul className="divide-y divide-base-300/50">
							{perf.data.site.domains.map((d) => <DomainLine key={d.host} d={d} />)}
							{!perf.data.site.domains.length && <li className="py-2 text-sm text-base-content/60">No website is attached yet. Add an address below.</li>}
						</ul>
						{write && perf.data.site.domains.length > 0 && <div><button className="btn btn-sm" disabled={busy} onClick={() => void run(async () => { await post(`/api/storefront/sites/${id}/check`, {}); perf.reload(); }, "Website checked")}>Check now</button></div>}
					</div>
				) : <div className="skeleton h-40 w-full" />}
			</Card>

			<SiteProfileForm theme={themes.data?.find((t) => t.id === f.theme_id)} value={s.profile} vars={s.vars} busy={busy} readOnly={!write} affiliatePhone={s.phone} onSave={(p) => void run(() => put(`/api/storefront/sites/${id}`, p), "Store details saved")} />

			<Card title="Theme" subtitle="The design of this store’s page, drawn with its own details and prices.">
				{themes.data ? <ThemePicker themes={themes.data} value={f.theme_id || null} site={preview.data} disabled={!write} onChange={(tid) => { setF({ ...f, theme_id: tid }); if (write) void run(() => put(`/api/storefront/sites/${id}`, { theme_id: tid }), "Theme changed — publish to update the page"); }} /> : <div className="skeleton h-40 w-full" />}
			</Card>

			<div className="grid gap-5 lg:grid-cols-2">
				<Card title="Store settings" actions={write && <button className="btn btn-primary btn-sm" disabled={busy || !settingsDirty} onClick={() => void run(() => put(`/api/storefront/sites/${id}`, { pixel_id: f.pixel_id, notes: f.notes, status: f.status }), "Store saved")}>Save</button>}>
					<div className="flex flex-col gap-3">
						<Field label="Pixel id (optional)"><input className="input input-sm w-full" value={f.pixel_id} onChange={(e) => setF({ ...f, pixel_id: e.target.value })} disabled={!write} /></Field>
						<Field label="Office notes"><input className="input input-sm w-full" value={f.notes} onChange={(e) => setF({ ...f, notes: e.target.value })} disabled={!write} /></Field>
						<label className="flex items-center gap-2 text-sm"><input type="checkbox" className="toggle toggle-sm toggle-primary" checked={f.status === "active"} disabled={!write} onChange={(e) => setF({ ...f, status: e.target.checked ? "active" : "disabled" })} /> Taking orders</label>
					</div>
				</Card>
				<Card title="Prices" subtitle="The default plus the affiliate’s markup. The office keeps its cut of the default only." actions={write && <button className="btn btn-primary btn-sm" disabled={busy || !pricesDirty} onClick={() => void run(() => put(`/api/storefront/sites/${id}/prices`, { markups }), "Prices saved")}>Save</button>}>
					<ul className="flex flex-col gap-3">
						{s.prices.map((p) => (
							<li key={p.product_id} className="flex items-center justify-between gap-3 text-sm">
								<div><p className="font-medium">{p.name}</p><p className="text-xs text-base-content/60">Default {naira(p.default)}</p></div>
								<div className="flex items-center gap-2"><span className="text-base-content/60">+₦</span><input type="number" min={0} className="input input-sm w-24" value={markups[p.product_id] ?? 0} disabled={!write} onChange={(e) => setMarkups({ ...markups, [p.product_id]: Number(e.target.value) })} /><span className="w-20 text-right font-semibold">{naira(p.default + (markups[p.product_id] ?? 0))}</span></div>
							</li>
						))}
					</ul>
				</Card>
			</div>

			<Card title="Addresses" subtitle="Where this store is shown. Point a domain at us and we serve the store; or the affiliate pastes the snippet on their own hosting.">
				<ul className="flex flex-col divide-y divide-base-300/50">
					{(dom.data?.domains ?? s.domains.map((h) => ({ host: h, mode: (s.domain_modes?.[h] ?? "stub") as DomainInfo["mode"], dns: null }))).map((d) => (
						<li key={d.host} className="flex flex-col gap-2 py-3">
							<div className="flex flex-wrap items-center gap-2">
								<a className="link font-medium" href={`https://${d.host}`} target="_blank" rel="noreferrer">{d.host}</a>
								<ModeBadge mode={d.mode} />
								<DnsBadge dns={d.dns} />
								{write && (
									<span className="ml-auto flex gap-1">
										<button className="btn btn-xs" disabled={busy} onClick={() => void run(() => put(`/api/storefront/sites/${id}/domains/${encodeURIComponent(d.host)}`, { mode: d.mode === "hosted" ? "stub" : "hosted" }), d.mode === "hosted" ? "Now a pasted snippet" : "Now served by us")}>{d.mode === "hosted" ? "Use the snippet instead" : "Serve it from here"}</button>
										<button className="btn btn-ghost btn-xs text-error" disabled={busy} aria-label={`Remove ${d.host}`} onClick={async () => (await confirmAction({ title: `Remove ${d.host}?`, message: d.mode === "hosted" ? "That domain stops showing this store at once." : "That site stops showing this store once you publish.", confirmText: "Remove", destructive: true })) && run(() => del(`/api/storefront/sites/${id}/domains/${encodeURIComponent(d.host)}`), "Address removed")}>Remove</button>
									</span>
								)}
							</div>
							{d.mode === "hosted" && d.dns?.state !== "connected" && <DnsInstructions host={d.host} edge={dom.data?.edge ?? s.edge ?? { host: "", ip: "" }} settingsLink />}
						</li>
					))}
					{!s.domains.length && <li className="py-2 text-sm text-base-content/60">No addresses yet.</li>}
				</ul>
				{s.domains.some((d) => s.domain_modes?.[d] === "hosted") && <div className="mt-2"><button className="btn btn-sm" disabled={dom.loading} onClick={() => dom.reload()}>{dom.loading && <span className="loading loading-spinner loading-xs" />}Check DNS now</button></div>}
				{write && (
					<div className="mt-4 flex flex-col gap-3 border-t border-base-300/60 pt-4">
						<div className="flex flex-wrap gap-2">
							<input className="input input-sm w-full max-w-xs" placeholder="shop.example.com" value={host} onChange={(e) => setHost(e.target.value)} />
							<button className="btn btn-sm btn-primary" disabled={busy || !host} onClick={() => void run(async () => { await post(`/api/storefront/sites/${id}/domains`, { host, mode: newMode }); setHost(""); }, "Address added")}>Add</button>
						</div>
						<div className="flex flex-wrap gap-4 text-sm">
							{(["hosted", "stub"] as const).map((m) => (
								<label key={m} className="flex cursor-pointer items-start gap-2"><input type="radio" className="radio radio-sm mt-0.5" name="new-mode" checked={newMode === m} onChange={() => setNewMode(m)} /><span><span className="font-medium">{MODES[m].label}</span><span className="block text-xs text-base-content/60">{MODES[m].help}</span></span></label>
							))}
						</div>
					</div>
				)}
			</Card>

			{(!s.domains.length || s.domains.some((d) => (s.domain_modes?.[d] ?? "stub") === "stub")) && (
				<Card title="Put it on their site" subtitle="For an address on the affiliate’s own hosting: paste this where the store should appear. It never needs changing again.">
					<pre className="overflow-x-auto rounded-box bg-base-200 p-4 text-xs">{s.embed}</pre>
					<button className="btn btn-sm mt-3" onClick={() => navigator.clipboard?.writeText(s.embed).then(() => toast.success("Copied"))}>Copy snippet</button>
					<p className="mt-4 text-sm text-base-content/70">
						<b>Thank-you address.</b> After an order the visitor is moved to <code>/thank-you</code> on the same site (without reloading, so nothing can fail), and that address is what a Meta Pixel page rule counts. For the address to also work when opened or reloaded, put <b>the same snippet</b> on a page at <code>/thank-you</code> (on cPanel: a folder named <code>thank-you</code> with an <code>index.php</code> or <code>index.html</code> holding it). A domain served from here does this by itself.
					</p>
				</Card>
			)}
		</>
	);
}
