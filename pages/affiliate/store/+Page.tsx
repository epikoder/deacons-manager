import { useEffect, useState } from "react";
import { get, post, put } from "@/api/client";
import { naira } from "@/ui/format";
import { changed, useQuery, useTitle } from "@/ui/hooks";
import { Card, Field, PageHeader } from "@/ui/kit";
import { DnsBadge, DnsInstructions, ModeBadge, type DomainInfo, type Edge } from "@/ui/domains";
import { DailyChart, DomainLine, HealthBadge, conversion, type SitePerf } from "@/ui/siteHealth";
import { SiteProfileForm, type Profile } from "@/ui/siteProfile";
import { ThemePicker } from "@/ui/themePicker";
import type { SiteSnapshot, Theme } from "@/ui/themeFrame";
import { fail, toast } from "@/ui/toast";

interface Site { slug: string; name: string; status: string; phone: string; theme_id: number | null; pixel_id: string; profile: Profile; vars: Record<string, string>; domains: string[]; prices: { product_id: number; code: string; name: string; books: number; default: number; markup: number; price: number }[]; published_at: string | null; pending: boolean; embed: string; url: string; domain_modes?: Record<string, "stub" | "hosted"> }
interface Saved { site: Site; publish: { published: boolean; changed?: boolean; message?: string } }

export default function Store() {
	useTitle("My store");
	const q = useQuery(() => get<Site>("/affiliate/site"), []);
	const themes = useQuery(() => get<Theme[]>("/affiliate/themes"), []);
	const preview = useQuery(() => get<SiteSnapshot>("/affiliate/site/preview"), [q.data?.theme_id]);
	const perf = useQuery(() => get<{ site: SitePerf; daily: { day: string; views: number; orders: number }[] }>("/affiliate/site/performance"), []);
	const dom = useQuery(() => get<{ domains: DomainInfo[]; edge: Edge }>("/affiliate/site/domains/status"), []);
	const [theme, setTheme] = useState(0);
	const [markups, setMarkups] = useState<Record<number, number>>({});
	const [busy, setBusy] = useState("");
	const s = q.data;
	useEffect(() => {
		if (s) {
			setTheme(s.theme_id ?? themes.data?.find((t) => t.is_default)?.id ?? 0);
			setMarkups(Object.fromEntries(s.prices.map((p) => [p.product_id, p.markup])));
		}
	}, [s, themes.data]);

	const saved = (r: Saved, what: string) => {
		q.setData(r.site);
		r.publish.published ? toast.success(`${what} saved and live${r.publish.changed ? "" : " (nothing new to publish)"}`) : toast.info(`${what} saved, but it isn’t live yet: ${r.publish.message ?? "try again shortly"}`);
	};
	const run = async (key: string, fn: () => Promise<Saved>, what: string) => {
		setBusy(key);
		try { saved(await fn(), what); } catch (e) { fail(e); } finally { setBusy(""); }
	};

	if (q.error) return <div className="card-box mx-auto max-w-md p-8 text-center"><h2 className="disp text-2xl">No store yet</h2><p className="mt-2 text-sm text-base-content/60">{q.error}</p></div>;
	if (!s) return <div className="skeleton h-64 w-full" />;

	const pricesDirty = changed(s.prices.map((p) => markups[p.product_id] ?? 0), s.prices.map((p) => p.markup));
	return (
		<>
			<PageHeader title="My store">Set your prices and look. Changes go live as soon as you save.{s.status !== "active" && " The office has switched your store off, so it isn’t taking orders."}</PageHeader>
			<div className="grid gap-5 lg:grid-cols-2">
				<Card title="Prices" subtitle="Add your own amount on top of the default price. Your markup is all yours." actions={<button className="btn btn-primary btn-sm" disabled={busy === "prices" || !pricesDirty} onClick={() => void run("prices", () => put("/affiliate/site/prices", { markups }), "Prices")}>{busy === "prices" && <span className="loading loading-spinner loading-xs" />}Save prices</button>}>
					<ul className="flex flex-col gap-4">
						{s.prices.map((p) => (
							<li key={p.product_id} className="flex flex-wrap items-center justify-between gap-3 text-sm">
								<div><p className="font-medium">{p.name}</p><p className="text-xs text-base-content/60">Default {naira(p.default)}</p></div>
								<div className="flex items-center gap-2"><span className="text-base-content/60">+₦</span><input type="number" min={0} className="input input-sm w-24" value={markups[p.product_id] ?? 0} onChange={(e) => setMarkups({ ...markups, [p.product_id]: Math.max(0, Number(e.target.value)) })} /><span className="w-24 text-right font-semibold">{naira(p.default + (markups[p.product_id] ?? 0))}</span></div>
							</li>
						))}
					</ul>
					<p className="mt-4 text-xs text-base-content/60">Customers pay the total shown. The office’s share is worked out on the default price only.</p>
				</Card>
			</div>
			<SiteProfileForm theme={themes.data?.find((t) => t.id === theme)} value={s.profile} vars={s.vars} busy={busy === "profile"} affiliatePhone={s.phone} onSave={(p) => void run("profile", () => put("/affiliate/site", p), "Your details")} />
			<Card title="Theme" subtitle="The design of your page. Each one is shown with your own name, phone and prices.">
				{themes.data ? <ThemePicker themes={themes.data} value={theme || null} site={preview.data} onChange={(tid) => { setTheme(tid); void run("theme", () => put("/affiliate/site", { theme_id: tid }), "Your theme"); }} /> : <div className="skeleton h-40 w-full" />}
			</Card>
			<Card title="How your website is doing" subtitle="Checked every 15 minutes. The last 30 days." actions={perf.data && <HealthBadge health={perf.data.site.health} />}>
				{perf.data ? (
					<div className="flex flex-col gap-5">
						<div className="grid gap-4 sm:grid-cols-3">
							{[["Page loads", String(perf.data.site.views)], ["Orders", String(perf.data.site.orders)], ["Orders per load", conversion(perf.data.site.conversion)]].map(([l, v]) => <div key={l}><p className="text-xs text-base-content/60">{l}</p><p className="disp text-3xl">{v}</p></div>)}
						</div>
						<DailyChart daily={perf.data.daily} />
						<ul className="divide-y divide-base-300/50">{perf.data.site.domains.map((d) => <DomainLine key={d.host} d={d} />)}</ul>
						{perf.data.site.domains.length > 0 && <div><button className="btn btn-sm" disabled={busy === "check"} onClick={() => { setBusy("check"); post("/affiliate/site/check").then(() => { toast.success("Checked"); perf.reload(); }).catch(fail).finally(() => setBusy("")); }}>{busy === "check" && <span className="loading loading-spinner loading-xs" />}Check now</button></div>}
					</div>
				) : <div className="skeleton h-32 w-full" />}
			</Card>
			<Card title="Where it shows" subtitle="The office sets these up with you.">
				<ul className="flex flex-col divide-y divide-base-300/50">
					{(dom.data?.domains ?? []).map((d) => (
						<li key={d.host} className="flex flex-col gap-2 py-3">
							<div className="flex flex-wrap items-center gap-2"><span className="font-medium">{d.host}</span><ModeBadge mode={d.mode} /><DnsBadge dns={d.dns} /></div>
							{d.mode === "hosted" && d.dns?.state !== "connected" && <DnsInstructions host={d.host} edge={dom.data?.edge ?? { host: "", ip: "" }} />}
						</li>
					))}
					{!s.domains.length && <li className="text-sm text-base-content/60">Not on a site yet.</li>}
				</ul>
				<p className="mt-3 text-xs text-base-content/60">{s.published_at ? `Last published ${new Date(s.published_at).toLocaleString("en-NG")}.` : "Not published yet."}{s.pending && " Some changes aren’t live."}</p>
				{s.pending && <button className="btn btn-sm mt-3" disabled={busy === "pub"} onClick={() => { setBusy("pub"); post("/affiliate/site/publish").then(() => { toast.success("Published"); q.reload(); }).catch(fail).finally(() => setBusy("")); }}>Publish now</button>}
			</Card>
		</>
	);
}
