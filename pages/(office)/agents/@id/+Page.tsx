import { useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { del, get, post, put, qs } from "@/api/client";
import { navigate } from "vike/client/router";
import { useCan } from "@/api/session";
import { AgentDialog } from "@/ui/agentDialog";
import { booksText, type Books } from "@/ui/books";
import { confirmAction } from "@/ui/confirm";
import { ago, date, dateTime, METHOD, naira, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Card, Field, PageHeader, Status, TableState, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { Credentials } from "@/ui/credentials";
import { EntryDialog, LedgerRows, type Entry } from "@/ui/stockDialogs";
import { fail, toast } from "@/ui/toast";

interface Detail {
	agent: { id: string; fullname: string; phone: string; email: string | null; state: string; held: number; pending: number; delivered: number; failed: number; open_counts: number; login_email: string | null; login_status: string | null; last_login_at: string | null };
	holdings: Record<string, number>;
	entries: Entry[];
	counts: { id: string; created_at: string; variance: Record<string, number>; status: string; note: string }[];
	delivery_pay: number;
	money: { owed: number; owed_orders: number; processing: number; processing_orders: number; paid: number; paid_orders: number; last_paid_on: string | null; oldest_unpaid: string | null };
	payments: { id: string; reference: string; method: string; status: string; amount: number; order_count: number; created_at: string; paid_at: string | null; note: string }[];
}
interface OrderLite {
	id: string;
	number: string;
	source: string;
	fullname: string | null;
	state: string;
	books: Books | null;
	delivery_status: string | null;
	assigned_on: string | null;
	delivered_on: string | null;
}

export default function AgentPage() {
	const id = usePageContext().routeParams.id!;
	const can = useCan();
	const q = useQuery(() => get<Detail>(`/api/agents/${id}`), [id]);
	const orders = useQuery(() => get<{ rows: OrderLite[] }>(`/api/orders${qs({ agent_id: id, per_page: 50 })}`).catch(() => ({ rows: [] as OrderLite[] })), [id]);
	const [tab, setTab] = useState("stock");
	const [editing, setEditing] = useState(false);
	const [moving, setMoving] = useState(false);
	const [login, setLogin] = useState(false);
	const [shown, setShown] = useState<{ email: string; password: string }>();
	const d = q.data;
	useTitle(d?.agent.fullname ?? "Agent");
	if (!d) return <div className="skeleton h-64 w-full" />;
	const a = d.agent;
	const write = can("agents", true);

	const resetPw = async () => {
		if (!(await confirmAction({ title: `Reset ${a.fullname}’s password?`, message: "They are signed out everywhere and get a new password you share with them.", confirmText: "Reset password", destructive: true }))) return;
		try {
			const r = await post<{ password: string }>(`/api/agents/${id}/login/reset-password`, {});
			setShown({ email: a.login_email!, password: r.password });
		} catch (e) {
			fail(e);
		}
	};
	const setStatus = async (status: "active" | "disabled") => {
		if (!(await confirmAction({ title: status === "disabled" ? `Disable ${a.fullname}’s login?` : `Enable ${a.fullname}’s login?`, message: status === "disabled" ? "They are signed out and can’t sign back in." : "They can sign in again.", confirmText: status === "disabled" ? "Disable" : "Enable", destructive: status === "disabled" }))) return;
		try {
			await post(`/api/agents/${id}/login/status`, { status });
			toast.success(`Login ${status}`);
			q.reload();
		} catch (e) {
			fail(e);
		}
	};
	const remove = async () => {
		if (!(await confirmAction({ title: `Delete ${a.fullname}?`, message: "Only possible when they have no orders or stock history.", confirmText: "Delete agent", destructive: true }))) return;
		try {
			await del(`/api/agents/${id}`);
			toast.success("Agent deleted");
			await navigate("/agents");
		} catch (e) {
			fail(e);
		}
	};

	return (
		<>
			<a href="/agents" className="btn btn-ghost btn-sm w-fit -ml-2">← Agents</a>
			<PageHeader
				title={a.fullname}
				actions={
					write && (
						<>
							<button className="btn btn-sm" onClick={() => setEditing(true)}>Edit</button>
							<button className="btn btn-primary btn-sm" onClick={() => setMoving(true)}>Record stock</button>
						</>
					)
				}
			>
				{a.phone} · {a.state}{a.email ? ` · ${a.email}` : ""}
			</PageHeader>

			<div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-5">
				<Tile tone={1} shape="sq" label="Books held" value={num(a.held)} hint={a.held < 0 ? "Negative: check the ledger" : "by the ledger"} />
				<Tile tone={5} shape="cd" label="Open orders" value={num(a.pending)} />
				<Tile tone={3} shape="di" label="Delivered" value={num(a.delivered)} hint={`${num(a.failed)} failed`} />
				<Tile tone={2} shape="tr" label="Delivery pay" value={naira(d.delivery_pay)} hint="on delivered orders" />
				<Tile tone={1} shape="ci" label="Owes the office" value={naira(d.money.owed)} hint={d.money.owed_orders ? `${num(d.money.owed_orders)} orders · oldest ${ago(d.money.oldest_unpaid)}` : `${naira(d.money.paid)} turned in`} />
			</div>

			<div role="tablist" className="tabs tabs-box w-fit">
				{[["stock", "Stock"], ["orders", "Orders"], ["payments", "Payments"], ["checks", `Stock checks${a.open_counts ? ` (${a.open_counts})` : ""}`], ["portal", "Portal login"]].map(([k, l]) => (
					<button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k!)}>{l}</button>
				))}
			</div>

			{tab === "stock" && (
				<>
					<Card title="Holding now" subtitle="Worked out from the ledger below.">
						{Object.keys(d.holdings).length ? (
							<ul className="grid gap-2 sm:grid-cols-2">
								{Object.entries(d.holdings).map(([s, n]) => (
									<li key={s} className="flex justify-between rounded-box bg-base-200 px-4 py-2 text-sm"><span>{s}</span><span className={`font-semibold tabular-nums ${n < 0 ? "text-error" : ""}`}>{n}</span></li>
								))}
							</ul>
						) : <p className="text-sm text-base-content/60">Nothing on record. Issue books to start their ledger.</p>}
					</Card>
					<Card title="Ledger" subtitle="Never edited. A mistake is voided, with a reason." pad={false}>
						<table className="table table-sm">
							<thead><tr><th>When</th><th>What</th><th>Book</th><th>Change</th><th>Detail</th><th>By</th><th /></tr></thead>
							<tbody>
								<LedgerRows rows={d.entries} onChanged={q.reload} canWrite={can("stock", true)} />
								<TableState empty={!d.entries.length} cols={7} emptyText="No movements yet" />
							</tbody>
						</table>
					</Card>
				</>
			)}

			{tab === "orders" && (
				<Card pad={false}>
					<table className="table table-sm">
						<thead><tr><th>Order</th><th>Customer</th><th>State</th><th>Books</th><th>Status</th><th>Assigned</th><th>Delivered</th></tr></thead>
						<tbody>
							{orders.data?.rows.map((o) => (
								<tr key={o.id}>
									<td data-primary data-label="Order" className="font-medium">{o.source} · {o.number}</td>
									<td data-label="Customer">{o.fullname}</td>
									<td data-label="State">{o.state}</td>
									<td data-label="Books">{booksText(o.books)}</td>
									<td data-label="Status"><Status value={o.delivery_status} /></td>
									<td data-label="Assigned">{dateTime(o.assigned_on)}</td>
									<td data-label="Delivered">{dateTime(o.delivered_on)}</td>
								</tr>
							))}
							<TableState loading={orders.loading} empty={!orders.data?.rows.length} cols={7} emptyText="No orders with this agent" />
						</tbody>
					</table>
				</Card>
			)}

			{tab === "payments" && (
				<Card title="Payments" subtitle="Money this agent has turned in for delivered orders (delivery pay kept out)." pad={false} actions={can("payments", true) && d.money.owed_orders > 0 ? <a className="btn btn-sm" href={`/payments?tab=orders&agent=${id}`}>Record a payment</a> : undefined}>
					<table className="table table-sm">
						<thead><tr><th>When</th><th>Reference</th><th>Orders</th><th>Amount</th><th>How</th><th>Status</th></tr></thead>
						<tbody>
							{d.payments.map((p) => (
								<tr key={p.id}>
									<td data-primary data-label="When">{p.paid_at ? dateTime(p.paid_at) : date(p.created_at)}</td>
									<td data-label="Reference" className="font-mono text-xs">{p.reference}</td>
									<td data-label="Orders">{num(p.order_count)}</td>
									<td data-label="Amount" className="font-semibold tabular-nums">{naira(p.amount)}</td>
									<td data-label="How">{METHOD[p.method] ?? p.method}</td>
									<td data-label="Status"><Status value={p.status} /></td>
								</tr>
							))}
							<TableState empty={!d.payments.length} cols={6} emptyText="No payments yet" />
						</tbody>
					</table>
				</Card>
			)}

			{tab === "checks" && (
				<Card title="Stock checks" subtitle="What the agent says they hold, against the ledger. Review differences on the Stock page." pad={false}>
					<table className="table table-sm">
						<thead><tr><th>When</th><th>Difference</th><th>Status</th><th>Note</th></tr></thead>
						<tbody>
							{d.counts.map((c) => (
								<tr key={c.id}>
									<td data-label="When">{dateTime(c.created_at)}</td>
									<td data-label="Difference">{Object.keys(c.variance).length ? Object.entries(c.variance).map(([s, n]) => `${s} ${n > 0 ? "+" : ""}${n}`).join(", ") : "Matches the ledger"}</td>
									<td data-label="Status"><Status value={c.status} /></td>
									<td data-label="Note">{c.note}</td>
								</tr>
							))}
							<TableState empty={!d.counts.length} cols={4} emptyText="No stock checks yet" />
						</tbody>
					</table>
				</Card>
			)}

			{tab === "portal" && (
				<Card title="Portal login" subtitle="Where the agent marks deliveries, records direct sales and counts their stock.">
					{a.login_status ? (
						<div className="flex flex-col gap-3">
							<dl className="kv"><dt>Email</dt><dd>{a.login_email}</dd><dt>Status</dt><dd><Status value={a.login_status} /></dd><dt>Last sign-in</dt><dd>{ago(a.last_login_at)}</dd></dl>
							{write && (
								<div className="flex flex-wrap gap-2">
									<button className="btn btn-sm" onClick={() => setLogin(true)}>Change email</button>
									<button className="btn btn-sm" onClick={() => void resetPw()}>Reset password</button>
									<button className="btn btn-sm" onClick={() => void setStatus(a.login_status === "active" ? "disabled" : "active")}>{a.login_status === "active" ? "Disable login" : "Enable login"}</button>
								</div>
							)}
						</div>
					) : (
						<div className="flex flex-col items-start gap-3">
							<p className="text-sm text-base-content/60">This agent can’t sign in yet.</p>
							{write && <button className="btn btn-primary btn-sm" onClick={() => setLogin(true)}>Create login</button>}
						</div>
					)}
					{write && <div className="mt-6 border-t border-base-300/60 pt-4"><button className="btn btn-ghost btn-sm text-error" onClick={() => void remove()}>Delete agent</button></div>}
				</Card>
			)}

			{editing && <AgentDialog agent={a} onClose={() => setEditing(false)} onDone={q.reload} />}
			{moving && <EntryDialog agentId={id} onClose={() => setMoving(false)} onDone={q.reload} />}
			{login && <LoginDialog agentId={id} email={a.login_email ?? a.email ?? ""} exists={!!a.login_status} onClose={() => setLogin(false)} onDone={(r) => { q.reload(); if (r.password) setShown({ email: r.email, password: r.password }); }} />}
			{shown && <Credentials who={shown} onClose={() => setShown(undefined)} />}
		</>
	);
}

function LoginDialog({ agentId, email, exists, onClose, onDone }: { agentId: string; email: string; exists: boolean; onClose: () => void; onDone: (r: { email: string; password: string | null }) => void }) {
	const [e, setE] = useState(email);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			onDone(await post(`/api/agents/${agentId}/login`, { email: e }));
			onClose();
		} catch (err) {
			fail(err);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Modal title={exists ? "Change login email" : "Create portal login"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !e || (exists && e === email)} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<Field label="Email" hint={exists ? undefined : "A password is made for them and shown once."}><input type="email" className="input input-sm w-full" value={e} onChange={(x) => setE(x.target.value)} /></Field>
		</Modal>
	);
}
