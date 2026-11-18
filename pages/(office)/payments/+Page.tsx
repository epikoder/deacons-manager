import { useEffect, useMemo, useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { download, get, post, qs } from "@/api/client";
import { useCan } from "@/api/session";
import { Combobox } from "@/ui/combobox";
import { confirmAction } from "@/ui/confirm";
import { ago, date, dateTime, METHOD, METHOD_SHORT, naira, num, todayISO } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Bars, Card, DayChart, Field, MoneyChart, PageHeader, Pager, Status, TableState, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface Payment { id: string; reference: string; agent_id: string; agent_name: string; method: string; status: string; amount: number; order_count: number; channel: string | null; fee: number | null; gateway_response: string | null; note: string; actor_name: string; created_at: string; paid_at: string | null }
interface AgentMoney { id: string; name: string; state: string; owed_orders: number; owed: number; processing: number; paid: number; oldest_unpaid: string | null; last_paid_on: string | null }
interface Summary {
	year: number;
	years: number[];
	owed: { owed_orders: number; owed: number; processing_orders: number; processing: number; oldest_unpaid: string | null };
	paid: { paid: number; paid_orders: number; paid_month: number; paid_today: number };
	methods: { method: string; amount: number; orders: number }[];
	months: { month: string; due: number; paid: number }[];
	daily: { day: string; paid: number }[];
	agents: AgentMoney[];
	recent: Payment[];
	online: boolean;
}
interface OrderRow { delivery_cost: number | null; id: string; number: string; source: string; fullname: string | null; state: string; agent_id: string | null; agent_name: string | null; delivered_on: string | null; payment_status: string; paid_on: string | null; amount_due: number | null; paid_amount: number | null; payment_method: string | null }
interface Skipped { id: string; number: string; reason: string }
interface Marked { marked: number; amount: number; agents: number; skipped: Skipped[] }

const TABS: [string, string][] = [["overview", "Money"], ["payments", "Payments"], ["orders", "Record payments"]];

export default function PaymentsPage() {
	useTitle("Payments");
	const can = useCan();
	const { urlParsed } = usePageContext();
	const [tab, setTab] = useState(TABS.some(([k]) => k === urlParsed.search.tab) ? urlParsed.search.tab! : "overview");
	const [year, setYear] = useState<number>();
	const summary = useQuery(() => get<Summary>(`/api/payments/summary${qs({ year })}`), [year]);
	const write = can("payments", true);
	const s = summary.data;
	const agents = s?.agents ?? [];

	return (
		<>
			<PageHeader
				title="Payments"
				actions={
					<>
						{s && tab === "overview" && (
							<select className="select select-sm" value={s.year} onChange={(e) => setYear(Number(e.target.value))} aria-label="Year">
								{[...new Set([s.year, ...s.years])].sort((a, b) => b - a).map((y) => <option key={y}>{y}</option>)}
							</select>
						)}
						{can("exports") && <button className="btn btn-sm" onClick={() => download("/api/exports/payments.csv", "payments.csv").catch(fail)}><Icon name="download" className="size-4" /> Export payments</button>}
					</>
				}
			>
				What agents owe for the orders they delivered, what they have turned in, and where the money came through. Agents pay online; you can also record payments here.
			</PageHeader>
			<div role="tablist" className="tabs tabs-box w-fit max-w-full">
				{TABS.filter(([k]) => k !== "orders" || can("orders")).map(([k, l]) => <button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k)}>{l}</button>)}
			</div>
			{s && !s.online && write && <div role="alert" className="alert alert-warning alert-soft"><span>Agents can’t pay online yet: the server has no Paystack key (<code>PAYSTACK_SECRET_KEY</code>). Payments can still be recorded by hand.</span></div>}
			{tab === "overview" && <Overview q={summary} />}
			{tab === "payments" && <Payments write={write} agents={agents} onChanged={summary.reload} />}
			{tab === "orders" && <Orders write={write} agents={agents} initialAgent={urlParsed.search.agent ?? ""} onChanged={summary.reload} />}
		</>
	);
}

// ── The money at a glance ───────────────────────────────────────────────────

function Overview({ q }: { q: ReturnType<typeof useQuery<Summary>> }) {
	const s = q.data;
	const [owingOnly, setOwingOnly] = useState(true);
	const online = s?.methods.find((m) => m.method === "paystack")?.amount ?? 0;
	const recorded = (s?.paid.paid ?? 0) - online;
	const rows = (s?.agents ?? []).filter((a) => !owingOnly || a.owed > 0 || a.processing > 0);
	return (
		<>
			{q.error && !s && <div className="alert alert-error"><span>{q.error}</span><button className="btn btn-sm" onClick={q.reload}>Retry</button></div>}
			<div className="grid gap-5 sm:grid-cols-2 xl:grid-cols-4">
				<Tile i={1} tone={1} shape="sq" label="Agents owe" value={naira(s?.owed.owed)} hint={`${num(s?.owed.owed_orders)} orders${s?.owed.oldest_unpaid ? ` · oldest ${ago(s.owed.oldest_unpaid)}` : ""}`} />
				<Tile i={2} tone={5} shape="cd" label="Being paid now" value={naira(s?.owed.processing)} hint={`${num(s?.owed.processing_orders)} orders in open payments`} />
				<Tile i={3} tone={3} shape="di" label={`Turned in ${s?.year ?? ""}`} value={naira(s?.paid.paid)} hint={`${naira(s?.paid.paid_month)} this month · ${naira(s?.paid.paid_today)} today`} />
				<Tile i={4} tone={2} shape="ci" label="Came in online" value={naira(online)} hint={`${naira(recorded)} recorded by the office`} />
			</div>

			<div className="grid gap-5 lg:grid-cols-3">
				<div className="lg:col-span-2">
					<Card title="Money by month" subtitle="What delivered orders came to, less agents’ delivery pay, beside what was turned in.">
						{s ? <MoneyChart months={s.months} /> : <div className="skeleton h-44 w-full" />}
					</Card>
				</div>
				<Card title="How it came in" subtitle={`${s?.year ?? ""}`}>
					<Bars tone={3} format={naira} rows={(s?.methods ?? []).map((m) => ({ label: METHOD_SHORT[m.method] ?? m.method, value: m.amount, hint: `${num(m.orders)} orders` }))} />
				</Card>
			</div>

			<Card title="Last 30 days" subtitle="Money turned in each day.">
				{s ? <DayChart days={s.daily.map((d) => ({ day: d.day, value: d.paid }))} /> : <div className="skeleton h-32 w-full" />}
				{s && <div className="mt-1 flex justify-between text-[10px] text-base-content/60"><span>{date(s.daily[0]?.day)}</span><span>today</span></div>}
			</Card>

			<Card title="Who owes what" pad={false} actions={<label className="label cursor-pointer gap-2 text-xs"><input type="checkbox" className="checkbox checkbox-xs" checked={owingOnly} onChange={(e) => setOwingOnly(e.target.checked)} />Only agents who owe</label>}>
				<table className="table table-sm">
					<thead><tr><th>Agent</th><th>State</th><th>Owes</th><th>Being paid</th><th>Turned in</th><th>Oldest unpaid</th><th>Last paid</th></tr></thead>
					<tbody>
						{rows.map((a) => (
							<tr key={a.id}>
								<td data-primary data-label="Agent" className="font-medium"><a href={`/agents/${a.id}`}>{a.name}</a></td>
								<td data-label="State">{a.state}</td>
								<td data-label="Owes" className={`tabular-nums ${a.owed > 0 ? "font-semibold" : ""}`}>{naira(a.owed)}<span className="text-base-content/60"> · {num(a.owed_orders)}</span></td>
								<td data-label="Being paid" className="tabular-nums">{a.processing ? naira(a.processing) : "—"}</td>
								<td data-label="Turned in" className="tabular-nums">{naira(a.paid)}</td>
								<td data-label="Oldest unpaid">{a.oldest_unpaid ? ago(a.oldest_unpaid) : "—"}</td>
								<td data-label="Last paid">{a.last_paid_on ? date(a.last_paid_on) : "—"}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!rows.length} cols={7} emptyText={owingOnly ? "No agent owes anything" : "No agents have delivered yet"} onRetry={q.reload} />
					</tbody>
				</table>
			</Card>

			<Card title="Latest payments" pad={false}>
				<table className="table table-sm">
					<thead><tr><th>When</th><th>Agent</th><th>Orders</th><th>Amount</th><th>How</th><th>Status</th></tr></thead>
					<tbody>
						{(s?.recent ?? []).map((p) => (
							<tr key={p.id}>
								<td data-primary data-label="When">{dateTime(p.paid_at ?? p.created_at)}</td>
								<td data-label="Agent">{p.agent_name}</td>
								<td data-label="Orders">{num(p.order_count)}</td>
								<td data-label="Amount" className="font-semibold tabular-nums">{naira(p.amount)}</td>
								<td data-label="How">{METHOD[p.method] ?? p.method}</td>
								<td data-label="Status"><Status value={p.status} /></td>
							</tr>
						))}
						<TableState loading={q.loading} empty={!s?.recent.length} cols={6} emptyText="No payments yet" />
					</tbody>
				</table>
			</Card>
		</>
	);
}

// ── Every payment ───────────────────────────────────────────────────────────

function Payments({ write, agents, onChanged }: { write: boolean; agents: AgentMoney[]; onChanged: () => void }) {
	const [find, setFind] = useState("");
	const [agent, setAgent] = useState("");
	const [status, setStatus] = useState("");
	const [method, setMethod] = useState("");
	const [from, setFrom] = useState("");
	const [to, setTo] = useState("");
	const [page, setPage] = useState(1);
	const [open, setOpen] = useState<string>();
	const dq = useDebounced(find);
	useEffect(() => setPage(1), [dq, agent, status, method, from, to]);
	const q = useQuery(() => get<{ rows: Payment[]; total: number; per_page: number }>(`/api/payments${qs({ q: dq, agent_id: agent, status, method, from, to, page, per_page: 25 })}`), [dq, agent, status, method, from, to, page]);
	return (
		<>
			<div className="flex flex-wrap items-center gap-2">
				<label className="input input-sm w-full max-w-xs"><Icon name="search" className="size-4 opacity-60" /><input placeholder="Reference or agent…" value={find} onChange={(e) => setFind(e.target.value)} /></label>
				<Combobox className="w-52" ariaLabel="Agent" placeholder="All agents" value={agent} onChange={setAgent} options={[{ value: "", label: "All agents" }, ...agents.map((a) => ({ value: a.id, label: a.name, hint: a.state }))]} />
				<select className="select select-sm w-40" aria-label="Status" value={status} onChange={(e) => setStatus(e.target.value)}><option value="">Any status</option><option value="success">Received</option><option value="pending">Being paid</option><option value="abandoned">Not completed</option><option value="failed">Failed</option></select>
				<select className="select select-sm w-52" aria-label="How" value={method} onChange={(e) => setMethod(e.target.value)}><option value="">Any way</option>{Object.entries(METHOD).map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
				<input type="date" className="input input-sm w-40" aria-label="From" value={from} onChange={(e) => setFrom(e.target.value)} />
				<input type="date" className="input input-sm w-40" aria-label="To" value={to} onChange={(e) => setTo(e.target.value)} />
			</div>
			<table className="table table-sm">
				<thead><tr><th>Started</th><th>Reference</th><th>Agent</th><th>Orders</th><th>Amount</th><th>How</th><th>Status</th><th>Paid</th></tr></thead>
				<tbody>
					{q.data?.rows.map((p) => (
						<tr key={p.id} className="cursor-pointer" onClick={() => setOpen(p.id)}>
							<td data-primary data-label="Started">{dateTime(p.created_at)}</td>
							<td data-label="Reference" className="font-mono text-xs">{p.reference}</td>
							<td data-label="Agent">{p.agent_name}</td>
							<td data-label="Orders">{num(p.order_count)}</td>
							<td data-label="Amount" className="font-semibold tabular-nums">{naira(p.amount)}</td>
							<td data-label="How">{METHOD[p.method] ?? p.method}</td>
							<td data-label="Status"><Status value={p.status} /></td>
							<td data-label="Paid">{p.paid_at ? dateTime(p.paid_at) : "—"}</td>
						</tr>
					))}
					<TableState loading={q.loading} error={q.error} empty={!q.data?.rows.length} cols={8} emptyText="No payments match" hint="Payments appear here when an agent pays, or when you record one." onRetry={q.reload} />
				</tbody>
			</table>
			{q.data && <Pager page={page} perPage={q.data.per_page} total={q.data.total} onPage={setPage} />}
			{open && <PaymentDialog id={open} write={write} onClose={() => setOpen(undefined)} onChanged={() => { q.reload(); onChanged(); }} />}
		</>
	);
}

function PaymentDialog({ id, write, onClose, onChanged }: { id: string; write: boolean; onClose: () => void; onChanged: () => void }) {
	const q = useQuery(() => get<{ payment: Payment; orders: { id: string; number: string; source: string; fullname: string | null; state: string; order_amount: number; delivery_cost: number; amount: number; delivered_on: string | null; payment_status: string }[] }>(`/api/payments/${id}`), [id]);
	const [busy, setBusy] = useState(false);
	const p = q.data?.payment;
	const act = async (path: string, done: string) => {
		setBusy(true);
		try {
			const r = await post<{ payment: Payment }>(`/api/payments/${id}/${path}`);
			toast.info(r.payment.status === "success" ? "The money has arrived. Orders are paid" : done);
			q.reload();
			onChanged();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	const cancel = async () => {
		if (!(await confirmAction({ title: "Cancel this payment?", message: "If Paystack hasn’t received the money, the orders go back to unpaid so the agent can pay again.", confirmText: "Cancel payment", destructive: true }))) return;
		await act("cancel", "Payment cancelled");
	};
	return (
		<Modal wide title="Payment" onClose={onClose} actions={<button className="btn btn-ghost btn-sm" onClick={onClose}>Close</button>}>
			{!p ? (q.error ? <p className="text-error">{q.error}</p> : <div className="skeleton h-40 w-full" />) : (
				<>
					<dl className="kv">
						<dt>Agent</dt><dd><a className="link" href={`/agents/${p.agent_id}`}>{p.agent_name}</a></dd>
						<dt>Amount</dt><dd className="font-semibold">{naira(p.amount)} for {num(p.order_count)} order{p.order_count === 1 ? "" : "s"}</dd>
						<dt>Status</dt><dd><Status value={p.status} />{p.gateway_response && p.status !== "success" ? <span className="ml-2 text-sm text-base-content/60">{p.gateway_response}</span> : null}</dd>
						<dt>How</dt><dd>{METHOD[p.method] ?? p.method}{p.channel ? ` · ${p.channel}` : ""}</dd>
						<dt>Reference</dt><dd className="font-mono text-xs">{p.reference}</dd>
						<dt>Started</dt><dd>{dateTime(p.created_at)} by {p.actor_name || "—"}</dd>
						{p.paid_at && (<><dt>Paid</dt><dd>{dateTime(p.paid_at)}</dd></>)}
						{p.fee != null && (<><dt>Paystack’s fee</dt><dd>{naira(p.fee / 100)}</dd></>)}
						{p.note && (<><dt>Note</dt><dd>{p.note}</dd></>)}
					</dl>
					<table className="table table-sm">
						<thead><tr><th>Order</th><th>Customer</th><th>Delivered</th><th>Customer paid</th><th>Delivery pay</th><th>Turned in</th></tr></thead>
						<tbody>
							{q.data!.orders.map((o) => (
								<tr key={o.id}>
									<td data-primary data-label="Order" className="font-medium">{o.source} · {o.number}</td>
									<td data-label="Customer">{o.fullname}<div className="text-base-content/60">{o.state}</div></td>
									<td data-label="Delivered">{date(o.delivered_on)}</td>
									<td data-label="Customer paid">{naira(o.order_amount)}</td>
									<td data-label="Delivery pay">{naira(o.delivery_cost)}</td>
									<td data-label="Turned in" className="font-semibold tabular-nums">{naira(o.amount)}</td>
								</tr>
							))}
						</tbody>
					</table>
					{write && p.method === "paystack" && p.status === "pending" && (
						<div className="flex flex-wrap gap-2 border-t border-base-300/60 pt-3">
							<button className="btn btn-sm" disabled={busy} onClick={() => void act("verify", "Paystack hasn’t received it yet")}>Check with Paystack</button>
							<button className="btn btn-sm btn-ghost text-error" disabled={busy} onClick={() => void cancel()}>Cancel payment</button>
						</div>
					)}
				</>
			)}
		</Modal>
	);
}

// ── Recording payments: chosen orders, or a range ───────────────────────────

function Orders({ write, agents, initialAgent, onChanged }: { write: boolean; agents: AgentMoney[]; initialAgent: string; onChanged: () => void }) {
	const [agent, setAgent] = useState(initialAgent);
	const [payment, setPayment] = useState("unpaid");
	const [from, setFrom] = useState("");
	const [to, setTo] = useState("");
	const [find, setFind] = useState("");
	const [page, setPage] = useState(1);
	const [picked, setPicked] = useState<Map<string, OrderRow>>(new Map());
	const [marking, setMarking] = useState<"paid" | "unpaid">();
	const [ranging, setRanging] = useState(false);
	const [result, setResult] = useState<{ title: string; r: Marked }>();
	const dq = useDebounced(find);
	useEffect(() => { setPage(1); setPicked(new Map()); }, [dq, agent, payment, from, to]);
	const q = useQuery(() => get<{ rows: OrderRow[]; total: number; per_page: number }>(`/api/orders${qs({ status: "delivered", payment, agent_id: agent, delivered_from: from, delivered_to: to, q: dq, page, per_page: 50 })}`), [dq, agent, payment, from, to, page]);
	const rows = q.data?.rows ?? [];
	const allOn = rows.length > 0 && rows.every((o) => picked.has(o.id));
	const toggle = (o: OrderRow) => setPicked((p) => { const n = new Map(p); n.has(o.id) ? n.delete(o.id) : n.set(o.id, o); return n; });
	const toggleAll = () => setPicked((p) => { const n = new Map(p); rows.forEach((o) => (allOn ? n.delete(o.id) : n.set(o.id, o))); return n; });
	const sum = [...picked.values()].reduce((n, o) => n + (o.paid_amount ?? o.amount_due ?? 0), 0);
	const done = (title: string, r: Marked) => { setResult({ title, r }); setPicked(new Map()); q.reload(); onChanged(); };

	return (
		<>
			<div className="flex flex-wrap items-center gap-2">
				<label className="input input-sm w-full max-w-xs"><Icon name="search" className="size-4 opacity-60" /><input placeholder="Customer, phone or order no…" value={find} onChange={(e) => setFind(e.target.value)} /></label>
				<Combobox className="w-52" ariaLabel="Agent" placeholder="All agents" value={agent} onChange={setAgent} options={[{ value: "", label: "All agents" }, ...agents.map((a) => ({ value: a.id, label: a.name, hint: a.state }))]} />
				<select className="select select-sm w-44" aria-label="Payment" value={payment} onChange={(e) => setPayment(e.target.value)}><option value="unpaid">To turn in</option><option value="processing">Being paid</option><option value="paid">Paid</option><option value="">All delivered</option></select>
				<label className="flex items-center gap-1 text-xs text-base-content/60">Delivered<input type="date" className="input input-sm w-36" aria-label="Delivered from" value={from} onChange={(e) => setFrom(e.target.value)} />to<input type="date" className="input input-sm w-36" aria-label="Delivered to" value={to} onChange={(e) => setTo(e.target.value)} /></label>
				{write && <button className="btn btn-sm ml-auto" onClick={() => setRanging(true)}>Update a date range…</button>}
			</div>
			<div>
				<table className="table table-sm">
					<thead>
						<tr>
							{write && <th className="w-10"><input type="checkbox" className="checkbox checkbox-sm" aria-label="Select this page" checked={allOn} disabled={!rows.length} onChange={toggleAll} /></th>}
							<th>Order</th><th>Customer</th><th>Agent</th><th>Delivered</th><th>To turn in</th><th>Payment</th><th>Paid</th>
						</tr>
					</thead>
					<tbody>
						{rows.map((o) => (
							<tr key={o.id} className={write ? "cursor-pointer" : ""} onClick={() => write && toggle(o)}>
								{write && <td data-actions><input type="checkbox" className="checkbox checkbox-sm" aria-label={`Select order ${o.number}`} checked={picked.has(o.id)} onChange={() => toggle(o)} onClick={(e) => e.stopPropagation()} /></td>}
								<td data-primary data-label="Order" className="font-medium">{o.source} · {o.number}</td>
								<td data-label="Customer">{o.fullname}<div className="text-base-content/60">{o.state}</div></td>
								<td data-label="Agent">{o.agent_name ?? "—"}</td>
								<td data-label="Delivered">{date(o.delivered_on)}</td>
								<td data-label="To turn in" className="tabular-nums">{naira(o.paid_amount ?? o.amount_due)}{o.payment_status === "unpaid" && o.delivery_cost == null && <div className="text-xs text-warning">pay not set</div>}</td>
								<td data-label="Payment"><Status value={o.payment_status} />{o.payment_method && <div className="text-xs text-base-content/60">{METHOD[o.payment_method] ?? o.payment_method}</div>}</td>
								<td data-label="Paid">{o.paid_on ? date(o.paid_on) : "—"}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!rows.length} cols={write ? 8 : 7} emptyText="No delivered orders match" hint="For thousands of older orders, the command line is quicker: deacons-server mark-paid --before YYYY-MM-DD" onRetry={q.reload} />
					</tbody>
				</table>
				{write && picked.size > 0 && (
					<div className="sticky bottom-0 mt-2 flex flex-wrap items-center justify-between gap-3 rounded-box border border-base-300 bg-base-100 px-5 py-3 shadow-sm">
						<p className="text-sm"><b>{num(picked.size)}</b> selected · <b className="tabular-nums">{naira(sum)}</b></p>
						<div className="flex flex-wrap gap-2">
							<button className="btn btn-ghost btn-sm" onClick={() => setPicked(new Map())}>Clear</button>
							<button className="btn btn-sm" onClick={() => setMarking("unpaid")}>Mark unpaid</button>
							<button className="btn btn-primary btn-sm" onClick={() => setMarking("paid")}>Mark paid…</button>
						</div>
					</div>
				)}
			</div>
			{q.data && <Pager page={page} perPage={q.data.per_page} total={q.data.total} onPage={setPage} />}
			{marking && <MarkDialog status={marking} ids={[...picked.keys()]} sum={sum} onClose={() => setMarking(undefined)} onDone={(r) => done(marking === "paid" ? "Marked paid" : "Marked unpaid", r)} />}
			{ranging && <RangeDialog agents={agents} agent={agent} from={from} to={to} onClose={() => setRanging(false)} onDone={(r) => done("Range updated", r)} />}
			{result && <ResultDialog title={result.title} r={result.r} onClose={() => setResult(undefined)} />}
		</>
	);
}

function MarkDialog({ status, ids, sum, onClose, onDone }: { status: "paid" | "unpaid"; ids: string[]; sum: number; onClose: () => void; onDone: (r: Marked) => void }) {
	const [paidOn, setPaidOn] = useState("");
	const [note, setNote] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			const r = await post<Marked>("/api/payments/mark", { order_ids: ids, status, paid_on: paidOn || undefined, note: note || undefined });
			onDone(r);
			onClose();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Modal title={status === "paid" ? "Mark orders paid" : "Mark orders unpaid"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className={`btn btn-sm ${status === "paid" ? "btn-primary" : "btn-error"}`} disabled={busy} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}{status === "paid" ? "Mark paid" : "Mark unpaid"}</button></>}>
			<p className="text-sm text-base-content/70">
				{status === "paid"
					? <>{num(ids.length)} order{ids.length === 1 ? "" : "s"}, {naira(sum)} in all. One payment is recorded for each agent, saying you recorded it.</>
					: <>{num(ids.length)} order{ids.length === 1 ? "" : "s"} go back to <b>to turn in</b>. Only payments recorded by hand can be undone; money that came in online can’t.</>}
			</p>
			{status === "paid" && <Field label="Paid on" hint="Leave empty for now."><input type="date" className="input input-sm w-full" max={todayISO()} value={paidOn} onChange={(e) => setPaidOn(e.target.value)} /></Field>}
			{status === "paid" && <Field label="Note (optional)"><input className="input input-sm w-full" maxLength={300} placeholder="Cash handed over at the office…" value={note} onChange={(e) => setNote(e.target.value)} /></Field>}
		</Modal>
	);
}

function RangeDialog({ agents, agent: a0, from: f0, to: t0, onClose, onDone }: { agents: AgentMoney[]; agent: string; from: string; to: string; onClose: () => void; onDone: (r: Marked) => void }) {
	const [agent, setAgent] = useState(a0);
	const [from, setFrom] = useState(f0);
	const [to, setTo] = useState(t0 || todayISO());
	const [status, setStatus] = useState<"paid" | "unpaid">("paid");
	const [paidOn, setPaidOn] = useState("");
	const [note, setNote] = useState("");
	const [busy, setBusy] = useState(false);
	const [seen, setSeen] = useState<{ key: string; in_range: number; result: Marked }>();
	const body = { from, to, agent_id: agent || undefined, status, paid_on: status === "paid" && paidOn ? paidOn : undefined, note: note || undefined };
	const key = JSON.stringify(body);
	const ready = !!from && !!to && from <= to;
	const run = async (preview: boolean) => {
		setBusy(true);
		try {
			const r = await post<{ in_range: number; result: Marked }>("/api/payments/mark-range", { ...body, preview });
			if (preview) {
				setSeen({ key, ...r });
			} else {
				onDone(r.result);
				onClose();
			}
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	const apply = async () => {
		const who = agent ? agents.find((x) => x.id === agent)?.name : "every agent";
		if (!(await confirmAction({ title: status === "paid" ? "Mark these orders paid?" : "Mark these orders unpaid?", message: `${num(seen!.result.marked)} order${seen!.result.marked === 1 ? "" : "s"} (${naira(seen!.result.amount)}) of ${who}, delivered ${date(from)} to ${date(to)}.`, confirmText: status === "paid" ? "Mark paid" : "Mark unpaid", destructive: status === "unpaid" }))) return;
		await run(false);
	};
	const current = seen?.key === key ? seen : undefined;
	return (
		<Modal wide title="Update a date range" onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-sm" disabled={busy || !ready} onClick={() => void run(true)}>Check what changes</button><button className="btn btn-primary btn-sm" disabled={busy || !current || current.result.marked === 0} onClick={() => void apply()}>Apply</button></>}>
			<p className="text-sm text-base-content/70">Every delivered order delivered between the two days, for one agent or all of them. Use it to bring older orders up to date. Check first: nothing changes until you press Apply.</p>
			<div className="grid gap-3 sm:grid-cols-2">
				<Field label="Delivered from"><input type="date" className="input input-sm w-full" max={todayISO()} value={from} onChange={(e) => setFrom(e.target.value)} /></Field>
				<Field label="Delivered to"><input type="date" className="input input-sm w-full" max={todayISO()} value={to} onChange={(e) => setTo(e.target.value)} /></Field>
				<Field label="Agent"><Combobox className="w-full" ariaLabel="Agent" placeholder="All agents" value={agent} onChange={setAgent} options={[{ value: "", label: "All agents" }, ...agents.map((x) => ({ value: x.id, label: x.name, hint: x.state }))]} /></Field>
				<Field label="Mark them"><select className="select select-sm w-full" value={status} onChange={(e) => setStatus(e.target.value as "paid" | "unpaid")}><option value="paid">Paid</option><option value="unpaid">Unpaid (recorded-by-hand payments only)</option></select></Field>
				{status === "paid" && <Field label="Paid on" hint="Leave empty for now."><input type="date" className="input input-sm w-full" max={todayISO()} value={paidOn} onChange={(e) => setPaidOn(e.target.value)} /></Field>}
				{status === "paid" && <Field label="Note (optional)"><input className="input input-sm w-full" maxLength={300} value={note} onChange={(e) => setNote(e.target.value)} /></Field>}
			</div>
			{current && (
				<div className="rounded-box bg-base-200 p-4 text-sm">
					<p><b>{num(current.in_range)}</b> delivered order{current.in_range === 1 ? "" : "s"} in this range. <b>{num(current.result.marked)}</b> would be marked {status}, {naira(current.result.amount)} across {num(current.result.agents || 0)} agent{current.result.agents === 1 ? "" : "s"}{status === "unpaid" ? "" : ""}.</p>
					{current.result.skipped.length > 0 && <Reasons skipped={current.result.skipped} />}
				</div>
			)}
		</Modal>
	);
}

function Reasons({ skipped }: { skipped: Skipped[] }) {
	const groups = useMemo(() => {
		const m = new Map<string, number>();
		skipped.forEach((s) => m.set(s.reason, (m.get(s.reason) ?? 0) + 1));
		return [...m.entries()];
	}, [skipped]);
	return (
		<ul className="mt-2 list-inside list-disc text-base-content/70">
			{groups.map(([r, n]) => <li key={r}>{num(n)} left alone: {r}</li>)}
		</ul>
	);
}

function ResultDialog({ title, r, onClose }: { title: string; r: Marked; onClose: () => void }) {
	return (
		<Modal title={title} onClose={onClose} actions={<button className="btn btn-primary btn-sm" onClick={onClose}>Done</button>}>
			<p className="text-sm"><b>{num(r.marked)}</b> order{r.marked === 1 ? "" : "s"} updated{r.marked ? `, ${naira(r.amount)}` : ""}.</p>
			{r.skipped.length > 0 && (
				<>
					<Reasons skipped={r.skipped} />
					<p className="text-xs text-base-content/60">Orders left alone: {r.skipped.slice(0, 12).map((s) => s.number).join(", ")}{r.skipped.length > 12 ? "…" : ""}</p>
				</>
			)}
		</Modal>
	);
}
