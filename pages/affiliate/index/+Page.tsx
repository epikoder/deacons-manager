import { get } from "@/api/client";
import { useSession } from "@/api/session";
import { greeting, naira, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Bars, Card, MonthChart, PageHeader, Tile } from "@/ui/kit";
import { HealthBadge, type SitePerf } from "@/ui/siteHealth";

interface Summary {
	figures: {
		totals: { orders: number; pending: number; delivered: number; failed: number; revenue: number; earned: number; outstanding: number };
		months: { month: string; orders: number; delivered: number; earned: number }[];
		states: { state: string; region: string; orders: number; delivered: number }[];
	};
	site: { slug: string; status: string } | null;
}

export default function Overview() {
	useTitle("Overview");
	const user = useSession()?.user;
	const q = useQuery(() => get<Summary>("/affiliate/summary"), []);
	const perf = useQuery(() => get<{ site: SitePerf }>("/affiliate/site/performance").catch(() => undefined), []);
	const f = q.data?.figures;
	const regions = Object.values((f?.states ?? []).reduce<Record<string, { label: string; value: number; hint: string; d: number }>>((acc, s) => {
		const r = (acc[s.region] ??= { label: s.region, value: 0, hint: "", d: 0 });
		r.value += s.orders;
		r.d += s.delivered;
		r.hint = `${r.d} delivered`;
		return acc;
	}, {})).sort((a, b) => b.value - a.value);
	return (
		<>
			<PageHeader title={user ? greeting(user.name) : "Overview"}>How your orders and earnings are doing. Earnings count once an order is delivered: what the customer paid, less the books, the office’s cut and delivery.</PageHeader>
			{q.error && !f && <div className="alert alert-error"><span>{q.error}</span><button className="btn btn-sm" onClick={q.reload}>Retry</button></div>}
			<div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
				<Tile tone={5} shape="cd" label="Earned" value={naira(f?.totals.earned)} hint="on delivered orders" />
				<Tile tone={1} shape="sq" label="Orders" value={num(f?.totals.orders)} hint={`${num(f?.totals.pending)} pending`} />
				<Tile tone={3} shape="di" label="Delivered" value={num(f?.totals.delivered)} hint={`${naira(f?.totals.revenue)} revenue`} />
				<Tile tone={2} shape="ci" label="Still to come" value={naira(f?.totals.outstanding)} hint="estimated, on pending orders" />
			</div>
			<Card title="Last 12 months" subtitle="Delivered orders fill the bar from the bottom."><MonthChart months={f?.months ?? []} /></Card>
			<div className="grid gap-5 md:grid-cols-2">
				<Card title="Where your orders go"><Bars tone={2} rows={regions} /></Card>
				<Card title="Top states"><Bars tone={3} rows={(f?.states ?? []).slice(0, 7).map((s) => ({ label: s.state, value: s.orders, hint: `${s.delivered} delivered` }))} /></Card>
			</div>
			{q.data?.site && (
				<Card title="Your website" subtitle={q.data.site.status === "active" ? "Taking orders" : "Switched off by the office"} actions={perf.data && <HealthBadge health={perf.data.site.health} />}>
					{perf.data && <p className="mb-3 text-sm text-base-content/70">{perf.data.site.views} page loads and {perf.data.site.orders} orders in the last 30 days.</p>}
					<a className="btn btn-sm" href="/affiliate/store">Prices, look and website status</a>
				</Card>
			)}
		</>
	);
}
