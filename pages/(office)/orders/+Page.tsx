import { useEffect, useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { download, get, post, patch, del, qs } from "@/api/client";
import { useCan } from "@/api/session";
import { BookPills, BooksEditor, booksText, useSubjects, type Books } from "@/ui/books";
import { Combobox } from "@/ui/combobox";
import { confirmAction } from "@/ui/confirm";
import { dateTime, METHOD, naira } from "@/ui/format";
import { changed, useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Field, PageHeader, Pager, Status, TableState } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface Order {
	id: string;
	number: string;
	source: string;
	email: string | null;
	fullname: string | null;
	phone: string | null;
	item: string;
	order_amount: number;
	address: string | null;
	state: string;
	delivery_status: string | null;
	delivery_cost: number | null;
	office_charge: number | null;
	books: Books | null;
	assigned_on: string | null;
	confirmed_on: string | null;
	delivered_on: string | null;
	archived_on: string | null;
	created_at: string | null;
	agent_id: string | null;
	agent_name: string | null;
	agent_state: string | null;
	failed_reason: string | null;
	agent_note: string | null;
	note: string | null;
	earning: number | null;
	payment_status: string;
	paid_on: string | null;
	amount_due: number | null;
	paid_amount: number | null;
	payment_method: string | null;
	payment_reference: string | null;
}
interface Page {
	rows: Order[];
	total: number;
	page: number;
	per_page: number;
}
interface AgentLite {
	id: string;
	fullname: string;
	state: string;
}

const VIEWS: { key: string; label: string; params: Record<string, string | boolean> }[] = [
	{ key: "all", label: "All", params: {} },
	{ key: "confirm", label: "To confirm", params: { confirmed: false, status: "pending" } },
	{ key: "assign", label: "Needs an agent", params: { confirmed: true, assigned: false, status: "pending" } },
	{ key: "out", label: "With agents", params: { assigned: true, status: "pending" } },
	{ key: "delivered", label: "Delivered", params: { status: "delivered" } },
	{ key: "failed", label: "Failed", params: { status: "failed" } },
	{ key: "archived", label: "Archived", params: { archived: true } },
];

function initialView(search: Record<string, string>): string {
	if (search.confirmed === "false") return "confirm";
	if (search.assigned === "false") return "assign";
	return "all";
}

export default function Orders() {
	useTitle("Orders");
	const can = useCan();
	const { urlParsed } = usePageContext();
	const [view, setView] = useState(initialView(urlParsed.search));
	const [q, setQ] = useState("");
	const [source, setSource] = useState("");
	const [state, setState] = useState("");
	const [page, setPage] = useState(1);
	const [open, setOpen] = useState<string>();
	const dq = useDebounced(q);
	const params = VIEWS.find((v) => v.key === view)!.params;
	const list = useQuery(() => get<Page>(`/api/orders${qs({ ...params, q: dq, source, state, page, per_page: 25 })}`), [view, dq, source, state, page]);
	const sources = useQuery(() => get<{ name: string }[]>("/api/sources").catch(() => []), []);
	useEffect(() => setPage(1), [view, dq, source, state]);
	const exportQuery = qs({ ...params, q: dq, source, state });

	return (
		<>
			<PageHeader
				title="Orders"
				actions={
					can("exports") && (
						<button className="btn btn-sm" onClick={() => download(`/api/exports/orders.csv${exportQuery}`, "orders.csv").catch(fail)}>
							<Icon name="download" className="size-4" /> Export this list
						</button>
					)
				}
			>
				Confirm orders, hand them to agents and follow them to delivery.
			</PageHeader>

			<div role="tablist" className="tabs tabs-box w-fit max-w-full">
				{VIEWS.map((v) => (
					<button key={v.key} role="tab" className={`tab ${view === v.key ? "tab-active" : ""}`} onClick={() => setView(v.key)}>
						{v.label}
					</button>
				))}
			</div>

			<div className="flex flex-wrap gap-2">
				<label className="input input-sm w-full max-w-xs">
					<Icon name="search" className="size-4 opacity-60" />
					<input placeholder="Name, phone, address or order no…" value={q} onChange={(e) => setQ(e.target.value)} />
				</label>
				<select className="select select-sm w-44" value={source} onChange={(e) => setSource(e.target.value)} aria-label="Source">
					<option value="">All sources</option>
					{(sources.data ?? []).map((s) => (
						<option key={s.name}>{s.name}</option>
					))}
				</select>
				<input className="input input-sm w-40" placeholder="State" value={state} onChange={(e) => setState(e.target.value)} />
			</div>

			<div>
				<table className="table table-sm">
					<thead>
						<tr>
							<th>Order</th>
							<th>Customer</th>
							<th>State</th>
							<th>Books</th>
							<th>Amount</th>
							<th>Status</th>
							<th>Agent</th>
							<th>Placed</th>
						</tr>
					</thead>
					<tbody>
						{list.data?.rows.map((o) => (
							<tr key={o.id} className="cursor-pointer" onClick={() => setOpen(o.id)}>
								<td data-primary data-label="Order" className="font-medium">
									{o.source} · {o.number}
									{!o.confirmed_on && <span className="badge badge-xs badge-info ml-2">new</span>}
								</td>
								<td data-label="Customer">
									{o.fullname}
									<div className="text-base-content/60">{o.phone}</div>
								</td>
								<td data-label="State">{o.state}</td>
								<td data-label="Books" className="max-w-56 truncate">{booksText(o.books)}</td>
								<td data-label="Amount">{naira(o.order_amount)}</td>
								<td data-label="Status">
									<Status value={o.delivery_status} />
										{o.delivery_status === "delivered" && o.payment_status !== "paid" && <div className="mt-1"><Status value={o.payment_status} /></div>}
								</td>
								<td data-label="Agent">{o.agent_name ?? "—"}</td>
								<td data-label="Placed">{dateTime(o.created_at)}</td>
							</tr>
						))}
						<TableState loading={list.loading} error={list.error} empty={!list.data?.rows.length} cols={8} emptyText="No orders match" hint="Try another tab or clear the search." onRetry={list.reload} />
					</tbody>
				</table>
			</div>
			{list.data && <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} />}
			{open && <OrderDialog id={open} onClose={() => setOpen(undefined)} onChanged={list.reload} canWrite={can("orders", true)} canPay={can("payments", true)} />}
		</>
	);
}

function OrderDialog({ id, onClose, onChanged, canWrite, canPay }: { id: string; onClose: () => void; onChanged: () => void; canWrite: boolean; canPay: boolean }) {
	const q = useQuery(() => get<{ order: Order; ledger: { id: string; kind: string; subject: string; qty: number; voided_at: string | null }[] }>(`/api/orders/${id}`), [id]);
	const agents = useQuery(() => get<AgentLite[]>("/api/agents").catch(() => []), []);
	const subjects = useSubjects();
	const [editing, setEditing] = useState(false);
	const [busy, setBusy] = useState(false);
	const [form, setForm] = useState({ address: "", state: "", order_amount: 0, delivery_cost: 0, note: "", books: {} as Books });
	const [agent, setAgent] = useState("");
	const o = q.data?.order;
	const formDirty = !!o && changed(form, { address: o.address ?? "", state: o.state, order_amount: o.order_amount, delivery_cost: o.delivery_cost ?? 0, note: o.note ?? "", books: o.books ?? {} });

	useEffect(() => {
		if (o) {
			setForm({ address: o.address ?? "", state: o.state, order_amount: o.order_amount, delivery_cost: o.delivery_cost ?? 0, note: o.note ?? "", books: o.books ?? {} });
			setAgent(o.agent_id ?? "");
		}
	}, [o]);

	const act = async (fn: () => Promise<unknown>, done: string) => {
		setBusy(true);
		try {
			await fn();
			toast.success(done);
			q.reload();
			onChanged();
			setEditing(false);
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};

	if (!o) return <Modal title="Order" onClose={onClose}>{q.error ? <p className="text-error">{q.error}</p> : <div className="skeleton h-40 w-full" />}</Modal>;
	const delivered = o.delivery_status === "delivered";
	const name = o.fullname || "this order";

	return (
		<Modal
			wide
			title={`${o.source} · ${o.number}`}
			onClose={onClose}
			actions={<button className="btn btn-ghost btn-sm" onClick={onClose}>Close</button>}
		>
			<div className="flex flex-wrap items-center gap-2">
				<Status value={o.delivery_status} />
				{o.archived_on && <span className="badge badge-sm badge-ghost">Archived</span>}
				{o.confirmed_on ? <span className="badge badge-sm badge-ghost no-shape">Confirmed {dateTime(o.confirmed_on)}</span> : <span className="badge badge-sm badge-info">Not confirmed</span>}
			</div>

			{!editing ? (
				<dl className="kv">
					<dt>Customer</dt><dd>{o.fullname} · {o.phone}{o.email ? ` · ${o.email}` : ""}</dd>
					<dt>Deliver to</dt><dd>{o.address}, {o.state}</dd>
					<dt>Item</dt><dd>{o.item}</dd>
					<dt>Books</dt><dd><BookPills books={o.books} /></dd>
					<dt>Amount</dt><dd>{naira(o.order_amount)} <span className="text-base-content/60">· office {naira(o.office_charge)} · delivery {naira(o.delivery_cost)}</span></dd>
					{delivered && (<><dt>Affiliate earned</dt><dd>{naira(o.earning)}</dd></>)}
						{delivered && (
							<>
								<dt>Agent’s money</dt>
								<dd className="flex flex-wrap items-center gap-2">
									<Status value={o.payment_status} />
									{o.payment_status === "paid" ? <span>{naira(o.paid_amount)} turned in {dateTime(o.paid_on)} · {METHOD[o.payment_method ?? ""] ?? o.payment_method}</span> : <span className="text-base-content/60">{o.delivery_cost == null ? "Set the delivery pay first: the agent can’t pay online until you do" : `${naira(o.amount_due)} to turn in (the amount less delivery pay)`}</span>}
									{canPay && o.payment_status === "unpaid" && <button className="btn btn-xs" disabled={busy} onClick={async () => (await confirmAction({ title: "Mark this order paid?", message: `${naira(o.amount_due)} from ${o.agent_name}. It is recorded as a payment you made by hand.`, confirmText: "Mark paid" })) && act(() => post("/api/payments/mark", { order_ids: [id], status: "paid" }), "Marked paid")}>Mark paid</button>}
									{canPay && o.payment_status === "paid" && o.payment_method !== "paystack" && <button className="btn btn-xs btn-ghost" disabled={busy} onClick={async () => (await confirmAction({ title: "Mark this order unpaid?", message: "Its recorded payment is taken back.", confirmText: "Mark unpaid", destructive: true })) && act(() => post("/api/payments/mark", { order_ids: [id], status: "unpaid" }), "Marked unpaid")}>Mark unpaid</button>}
								</dd>
							</>
						)}
					<dt>Agent</dt><dd>{o.agent_name ? `${o.agent_name} (${o.agent_state})` : "Not assigned"}</dd>
					{o.failed_reason && (<><dt>Failed because</dt><dd className="text-error">{o.failed_reason}</dd></>)}
					{o.agent_note && (<><dt>Agent’s note</dt><dd>{o.agent_note}</dd></>)}
					{o.note && (<><dt>Office note</dt><dd>{o.note}</dd></>)}
				</dl>
			) : (
				<div className="grid gap-3 sm:grid-cols-2">
					<Field label="Address"><input className="input input-sm w-full" value={form.address} onChange={(e) => setForm({ ...form, address: e.target.value })} /></Field>
					<Field label="State"><input className="input input-sm w-full" value={form.state} onChange={(e) => setForm({ ...form, state: e.target.value })} /></Field>
					<Field label="Amount (₦)" hint="Changing it re-works the office charge."><input type="number" className="input input-sm w-full" value={form.order_amount} onChange={(e) => setForm({ ...form, order_amount: Number(e.target.value) })} /></Field>
					<Field label="Delivery pay (₦)" hint="What the agent is paid; comes off the affiliate’s earning."><input type="number" className="input input-sm w-full" value={form.delivery_cost} onChange={(e) => setForm({ ...form, delivery_cost: Number(e.target.value) })} /></Field>
					<div className="sm:col-span-2"><Field label="Note"><input className="input input-sm w-full" value={form.note} onChange={(e) => setForm({ ...form, note: e.target.value })} /></Field></div>
					{!delivered && <div className="sm:col-span-2"><Field label="Books in this order" hint="They leave the agent’s stock when it’s delivered."><BooksEditor subjects={subjects} value={form.books} onChange={(b) => setForm({ ...form, books: b })} /></Field></div>}
				</div>
			)}

			{q.data && q.data.ledger.length > 0 && (
				<p className="text-xs text-base-content/60">Stock: {q.data.ledger.filter((l) => !l.voided_at).map((l) => `${l.subject} ${l.qty}`).join(", ") || "none now"}</p>
			)}

			{canWrite && (
				<div className="flex flex-wrap items-center gap-2 border-t border-base-300/60 pt-3">
					{editing ? (
						<>
							<button className="btn btn-primary btn-sm" disabled={busy || !formDirty} onClick={() => act(() => patch(`/api/orders/${id}`, delivered ? { delivery_cost: form.delivery_cost, note: form.note } : { address: form.address, state: form.state, order_amount: form.order_amount, delivery_cost: form.delivery_cost, note: form.note, books: form.books }), "Order saved")}>Save changes</button>
							<button className="btn btn-ghost btn-sm" onClick={() => setEditing(false)}>Cancel</button>
						</>
					) : (
						<button className="btn btn-sm" onClick={() => setEditing(true)}>Edit</button>
					)}
					{!o.confirmed_on && !o.archived_on && (
						<button className="btn btn-sm btn-primary" disabled={busy} onClick={async () => (await confirmAction({ title: `Confirm ${name}’s order?`, message: "The customer has agreed to take the books.", confirmText: "Confirm order" })) && act(() => post(`/api/orders/${id}/confirm`), "Order confirmed")}>Confirm</button>
					)}
					{!delivered && !o.archived_on && (
						<span className="flex items-center gap-2">
							<Combobox className="w-56" ariaLabel="Agent" placeholder="Search agents…" value={agent} onChange={setAgent} options={(agents.data ?? []).map((a) => ({ value: a.id, label: a.fullname, hint: a.state }))} />
							<button className="btn btn-sm" disabled={busy || !agent || agent === o.agent_id} onClick={async () => (await confirmAction({ title: `Hand this order to ${agents.data?.find((a) => a.id === agent)?.fullname}?`, confirmText: "Hand over" })) && act(() => post(`/api/orders/${id}/assign`, { agent_id: agent }), "Order handed over")}>{o.agent_id ? "Reassign" : "Assign"}</button>
						</span>
					)}
					{o.agent_id && !delivered && (
						<button className="btn btn-sm btn-ghost" disabled={busy} onClick={async () => (await confirmAction({ title: "Take this order back from its agent?", confirmText: "Take back" })) && act(() => post(`/api/orders/${id}/unassign`), "Order taken back")}>Unassign</button>
					)}
					{o.agent_id && !delivered && !o.archived_on && o.delivery_status !== "failed" && (
						<>
							<button className="btn btn-sm btn-success" disabled={busy} onClick={async () => (await confirmAction({ title: `Mark ${name}’s order delivered?`, message: <div className="flex flex-col gap-2"><BookPills books={o.books} /><span>leave {o.agent_name}’s stock.</span></div>, confirmText: "Mark delivered" })) && act(() => post(`/api/orders/${id}/deliver`, {}), "Order delivered")}>Mark delivered</button>
							<button className="btn btn-sm btn-error" disabled={busy} onClick={async () => { const r = await confirmAction({ title: "Mark as not delivered?", message: "The agent couldn’t deliver it. It stays with them until it is reopened.", confirmText: "Mark failed", destructive: true, reason: { label: "Why?" } }); if (r) void act(() => post(`/api/orders/${id}/fail`, { reason: r.reason }), "Order marked failed"); }}>Failed</button>
						</>
					)}
					{(delivered || o.delivery_status === "failed") && (
						<button className="btn btn-sm" disabled={busy} onClick={async () => (await confirmAction({ title: "Reopen this order?", message: delivered ? "Its books go back into the agent’s stock and the delivery is undone." : "It becomes pending again.", confirmText: "Reopen" })) && act(() => post(`/api/orders/${id}/reopen`), "Order reopened")}>Reopen</button>
					)}
					{!delivered && (o.archived_on ? (
						<button className="btn btn-sm btn-ghost" disabled={busy} onClick={() => act(() => post(`/api/orders/${id}/unarchive`), "Order restored")}>Restore</button>
					) : (
						<button className="btn btn-sm btn-ghost" disabled={busy} onClick={async () => (await confirmAction({ title: "Archive this order?", message: "It is hidden from lists and charts (use for repeat submissions). You can restore it.", confirmText: "Archive" })) && act(() => post(`/api/orders/${id}/archive`), "Order archived")}>Archive</button>
					))}
					{!delivered && (
						<button className="btn btn-sm btn-ghost text-error" disabled={busy} onClick={async () => { if (await confirmAction({ title: "Delete this order for good?", message: "This can’t be undone. Archive it instead if it’s only a duplicate.", confirmText: "Delete order", destructive: true })) { await act(() => del(`/api/orders/${id}`), "Order deleted"); onClose(); } }}>Delete</button>
					)}
				</div>
			)}
			
		</Modal>
	);
}
