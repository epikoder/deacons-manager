import { useState } from "react";
import { get, qs } from "@/api/client";
import { useCan, useSession } from "@/api/session";
import { useQuery, useTitle } from "@/ui/hooks";
import { Bars, Card, MonthChart, PageHeader, Status, Tile } from "@/ui/kit";
import { dateTime, greeting, naira, num } from "@/ui/format";

interface Overview {
	year: number;
	years: number[];
	totals: { orders: number; unconfirmed: number; unassigned: number; with_agents: number; delivered: number; failed: number; revenue: number; affiliate_earnings: number; delivery_pay: number; office_charges: number };
	money: { owed: number; owed_orders: number; processing: number; paid_year: number };
	months: { month: string; orders: number; delivered: number; revenue: number }[];
	sources: { source: string; orders: number; delivered: number; revenue: number }[];
	states: { state: string; region: string; orders: number; delivered: number; pending: number }[];
	regions: { region: string; orders: number; delivered: number; pending: number }[];
	stock: { books_held: number; agents_negative: number; open_counts: number; agents: number };
	site_problems: number;
	recent: { id: string; number: string; source: string; fullname: string; state: string; item: string; order_amount: number; delivery_status: string; created_at: string }[];
}

export default function Page() {
	useTitle("Overview");
	const user = useSession()?.user;
	const can = useCan();
	const [year, setYear] = useState<number>();
	const q = useQuery(() => get<Overview>(`/api/overview${qs({ year })}`), [year]);
	const d = q.data;
	const t = d?.totals;
	// Everything the list below counts, so the big number is the sum of what is shown under it.
	const waiting = t && d ? t.unconfirmed + t.unassigned + d.stock.open_counts + d.stock.agents_negative + d.site_problems : 0;

	return (
		<>
			<PageHeader
				title={user ? greeting(user.name) : "Overview"}
				actions={
					d && (
						<select className="select select-sm" value={d.year} onChange={(e) => setYear(Number(e.target.value))} aria-label="Year">
							{[...new Set([d.year, ...d.years])].sort((a, b) => b - a).map((y) => (
								<option key={y}>{y}</option>
							))}
						</select>
					)
				}
			>
				What needs the office first, then the year in numbers.
			</PageHeader>

			{q.error && !d && (
				<div className="alert alert-error">
					<span>{q.error}</span>
					<button className="btn btn-sm" onClick={q.reload}>
						Retry
					</button>
				</div>
			)}

			<div className="grid gap-5 xl:grid-cols-5">
				<section className="hero-panel arrive p-7 xl:col-span-2">
					<p className="text-sm font-semibold opacity-70">Waiting on you</p>
					<p className="disp mt-2 text-7xl leading-[0.95]">{t ? num(waiting) : "…"}</p>
					<ul className="mt-5 flex flex-col gap-2 text-sm">
						<li className="flex items-center justify-between gap-3">
							<span className="flex items-center gap-2"><span className="sh sh-sq" style={{ ["--c" as string]: "var(--cat-1)" }} />Orders to confirm</span>
							<a className="pill" href="/orders?confirmed=false">{num(t?.unconfirmed)}</a>
						</li>
						<li className="flex items-center justify-between gap-3">
							<span className="flex items-center gap-2"><span className="sh sh-ci" style={{ ["--c" as string]: "var(--cat-5)" }} />Confirmed, no agent yet</span>
							<a className="pill" href="/orders?assigned=false&confirmed=true">{num(t?.unassigned)}</a>
						</li>
						<li className="flex items-center justify-between gap-3">
							<span className="flex items-center gap-2"><span className="sh sh-di" style={{ ["--c" as string]: "var(--cat-3)" }} />Stock differences to review</span>
							<a className="pill" href="/stock?tab=differences">{num(d?.stock.open_counts)}</a>
						</li>
						<li className="flex items-center justify-between gap-3">
							<span className="flex items-center gap-2"><span className="sh sh-tr" style={{ ["--c" as string]: "var(--cat-2)" }} />Agents holding negative stock</span>
							<a className="pill" href="/stock">{num(d?.stock.agents_negative)}</a>
						</li>
						<li className="flex items-center justify-between gap-3">
							<span className="flex items-center gap-2"><span className="sh sh-sq" style={{ ["--c" as string]: "var(--cat-4)" }} />Affiliate websites with a problem</span>
							<a className="pill" href="/storefronts?tab=performance">{num(d?.site_problems)}</a>
						</li>
					</ul>
				</section>
				<div className="grid gap-5 sm:grid-cols-2 xl:col-span-3">
					<Tile i={1} tone={1} shape="sq" label="Orders this year" value={num(t?.orders)} hint={`${num(t?.with_agents)} out with agents`} />
					<Tile i={2} tone={3} shape="di" label="Delivered" value={num(t?.delivered)} hint={`${num(t?.failed)} failed`} />
					<Tile i={3} tone={5} shape="cd" label="Revenue delivered" value={naira(t?.revenue)} hint={`Office charges ${naira(t?.office_charges)}`} />
					<Tile i={4} tone={2} shape="ci" label="Owed to affiliates" value={naira(t?.affiliate_earnings)} hint={`Agents’ delivery pay ${naira(t?.delivery_pay)}`} />
				</div>
			</div>

			{can("payments") && (
				<Card title="Money from agents" subtitle="What agents still have to turn in for the orders they delivered, and what has come in." actions={<a className="btn btn-sm" href="/payments">Open payments</a>}>
					<div className="grid gap-4 sm:grid-cols-3">
						<div><p className="text-xs font-semibold text-base-content/55">Owed by agents</p><p className="disp text-4xl">{naira(d?.money.owed)}</p><p className="text-sm text-base-content/60">{num(d?.money.owed_orders)} delivered orders</p></div>
						<div><p className="text-xs font-semibold text-base-content/55">Being paid now</p><p className="disp text-4xl">{naira(d?.money.processing)}</p><p className="text-sm text-base-content/60">in open online payments</p></div>
						<div><p className="text-xs font-semibold text-base-content/55">Turned in {d?.year}</p><p className="disp text-4xl">{naira(d?.money.paid_year)}</p><p className="text-sm text-base-content/60">online and recorded</p></div>
					</div>
				</Card>
			)}

			<div className="grid gap-5 lg:grid-cols-3">
				<div className="lg:col-span-2">
					<Card title="Orders by month" subtitle="Delivered orders fill the bar from the bottom.">
						{d ? <MonthChart months={d.months} /> : <div className="skeleton h-44 w-full" />}
					</Card>
				</div>
				<Card title="Where orders come from">
					<Bars tone={1} rows={(d?.sources ?? []).slice(0, 8).map((s) => ({ label: s.source, value: s.orders, hint: `${s.delivered} delivered` }))} />
				</Card>
			</div>

			<div className="grid gap-5 lg:grid-cols-3">
				<Card title="Regions" subtitle="Where books are going.">
					<Bars tone={2} rows={(d?.regions ?? []).map((r) => ({ label: r.region, value: r.orders, hint: `${r.pending} pending` }))} />
				</Card>
				<Card title="Top states">
					<Bars tone={3} rows={(d?.states ?? []).slice(0, 8).map((s) => ({ label: s.state, value: s.orders, hint: `${s.delivered} delivered` }))} />
				</Card>
				<Card title="Stock out in the field" subtitle={`${num(d?.stock.agents)} agents`}>
					<p className="disp text-6xl">{num(d?.stock.books_held)}</p>
					<p className="mt-1 text-sm text-base-content/60">books held by agents, by the ledger</p>
					<a className="btn btn-sm mt-4" href="/stock">Open stock</a>
				</Card>
			</div>

			<Card title="Latest orders" pad={false} actions={<a className="btn btn-sm" href="/orders">All orders</a>}>
				<div className="overflow-x-auto">
					<table className="table table-sm">
						<thead>
							<tr><th>Order</th><th>Customer</th><th>State</th><th>Item</th><th>Amount</th><th>Status</th><th>Placed</th></tr>
						</thead>
						<tbody>
							{(d?.recent ?? []).map((o) => (
								<tr key={o.id}>
									<td data-primary data-label="Order" className="font-medium">{o.source} · {o.number}</td>
									<td data-label="Customer">{o.fullname}</td>
									<td data-label="State">{o.state}</td>
									<td data-label="Item">{o.item}</td>
									<td data-label="Amount">{naira(o.order_amount)}</td>
									<td data-label="Status"><Status value={o.delivery_status} /></td>
									<td data-label="Placed">{dateTime(o.created_at)}</td>
								</tr>
							))}
							{d && !d.recent.length && <tr><td colSpan={7} data-full className="py-8 text-center">No orders yet</td></tr>}
						</tbody>
					</table>
				</div>
			</Card>
		</>
	);
}
