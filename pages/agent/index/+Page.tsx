import { useEffect, useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { download, get, post, qs } from "@/api/client";
import { useSession } from "@/api/session";
import { BookPills, type Books } from "@/ui/books";
import { confirmAction } from "@/ui/confirm";
import { dateTime, greeting, naira, num } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { PageHeader, Pager, Status, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface Summary { holdings: Record<string, number>; orders: { pending: number; delivered: number; failed: number }; delivery_pay: number; last_count: { status: string; at: string } | null; money: { owed: number; owed_orders: number; processing: number } }
interface Order { id: string; number: string; fullname: string | null; phone: string | null; item: string; order_amount: number; address: string | null; state: string; delivery_status: string; delivery_cost: number | null; books: Books | null; assigned_on: string | null; delivered_on: string | null; failed_reason: string | null; agent_note: string | null; payment_status: string; paid_on: string | null; amount_due: number | null }

export default function Deliveries() {
	useTitle("Deliveries");
	const user = useSession()?.user;
	// A link can open the Delivered tab already filtered to what is still to be turned in (?status=delivered&payment=unpaid).
	const { urlParsed } = usePageContext();
	const [status, setStatus] = useState(["pending", "delivered", "failed"].includes(urlParsed.search.status ?? "") ? urlParsed.search.status! : "pending");
	const [payment, setPayment] = useState(urlParsed.search.payment === "unpaid" || urlParsed.search.payment === "paid" ? urlParsed.search.payment : "");
	const [find, setFind] = useState("");
	const dq = useDebounced(find);
	const [page, setPage] = useState(1);
	useEffect(() => setPage(1), [status, payment, dq]);
	useEffect(() => { if (status !== "delivered") setPayment(""); }, [status]);
	const summary = useQuery(() => get<Summary>("/agent/summary"), []);
	const list = useQuery(() => get<{ rows: Order[]; total: number; per_page: number }>(`/agent/orders${qs({ status, payment, q: dq, page, per_page: 20 })}`), [status, payment, dq, page]);
	const [note, setNote] = useState<Order>();
	const refresh = () => { list.reload(); summary.reload(); };

	const deliver = async (o: Order) => {
		if (!(await confirmAction({ title: `Delivered to ${o.fullname}?`, message: <div className="flex flex-col gap-2"><BookPills books={o.books} /><span>come off your stock.</span></div>, confirmText: "Yes, delivered" }))) return;
		try { await post(`/agent/orders/${o.id}/deliver`); toast.success("Marked delivered — thank you"); refresh(); } catch (e) { fail(e); }
	};
	const failIt = async (o: Order) => {
		const r = await confirmAction({ title: "Couldn’t deliver?", message: "The office is told, and the books stay on your stock.", confirmText: "Couldn’t deliver", destructive: true, reason: { label: "What happened?" } });
		if (!r) return;
		try { await post(`/agent/orders/${o.id}/fail`, { reason: r.reason }); toast.info("The office has been told"); refresh(); } catch (e) { fail(e); }
	};
	const s = summary.data;

	return (
		<>
			<PageHeader title={user ? greeting(user.name) : "Deliveries"} actions={<button className="btn btn-sm" onClick={() => download("/agent/export/orders.csv", "my-orders.csv").catch(fail)}><Icon name="download" className="size-4" /> My records</button>}>
				Your deliveries. Mark each one as you finish so the stock you hold stays right.
			</PageHeader>
			<div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
				<Tile tone={5} shape="cd" label="To deliver" value={num(s?.orders.pending)} />
				<Tile tone={3} shape="di" label="Delivered" value={num(s?.orders.delivered)} hint={`${naira(s?.delivery_pay)} earned`} />
				<Tile tone={1} shape="sq" label="Books on you" value={num(s ? Object.values(s.holdings).reduce((a, n) => a + n, 0) : undefined)} hint={<a className="underline" href="/agent/stock">See stock</a>} />
				<Tile tone={2} shape="tr" label="To turn in" value={naira(s ? s.money.owed + s.money.processing : undefined)} hint={<a className="underline" href="/agent?status=delivered&payment=unpaid">{s?.money.owed_orders ? `${num(s.money.owed_orders)} order${s.money.owed_orders === 1 ? "" : "s"} · See them` : "Payments"}</a>} />
			</div>

			<div role="tablist" className="tabs tabs-box w-fit">
				{[["pending", "To deliver"], ["delivered", "Delivered"], ["failed", "Couldn’t deliver"]].map(([k, l]) => <button key={k} role="tab" className={`tab ${status === k ? "tab-active" : ""}`} onClick={() => setStatus(k!)}>{l}</button>)}
			</div>

			<div className="flex flex-wrap items-center gap-2">
				<label className="input input-sm w-full max-w-xs">
					<Icon name="search" className="size-4 opacity-60" />
					<input placeholder="Customer, address or order no…" aria-label="Search deliveries" value={find} onChange={(e) => setFind(e.target.value)} />
				</label>
				{status === "delivered" && (
					<div role="group" aria-label="Money" className="join">
						{[["", "All"], ["unpaid", `To turn in${s?.money.owed_orders ? ` (${s.money.owed_orders})` : ""}`], ["paid", "Paid"]].map(([k, l]) => (
							<button key={k} className={`btn btn-sm join-item ${payment === k ? "btn-active" : ""}`} aria-pressed={payment === k} onClick={() => setPayment(k!)}>{l}</button>
						))}
					</div>
				)}
				{(find || payment) && <button className="btn btn-ghost btn-sm" onClick={() => { setFind(""); setPayment(""); }}>Clear</button>}
				{status === "delivered" && payment === "unpaid" && !!s?.money.owed_orders && <a className="btn btn-sm btn-primary ml-auto" href="/agent/payments">Pay {naira(s.money.owed)}</a>}
			</div>

			<div className="flex flex-col gap-3">
				{list.data?.rows.map((o) => (
					<article key={o.id} className="card-box p-5">
						<div className="flex flex-wrap items-start justify-between gap-2">
							<div>
								<h3 className="disp text-lg">{o.fullname}</h3>
								<a className="link text-sm" href={`tel:${o.phone}`}>{o.phone}</a>
							</div>
							<Status value={o.delivery_status} />
						</div>
						<p className="mt-2 text-sm">{o.address}, {o.state}</p>
						<div className="mt-2"><BookPills books={o.books} /></div>
						<p className="mt-1 text-sm"><span className="text-base-content/60">Collect </span><b>{naira(o.order_amount)}</b> · order {o.number}</p>
						{o.failed_reason && <p className="mt-2 text-sm text-error">Couldn’t deliver: {o.failed_reason}</p>}
						{o.agent_note && <p className="mt-2 text-sm">Your note: {o.agent_note}</p>}
						{o.delivered_on && (
								<p className="mt-2 flex flex-wrap items-center gap-2 text-xs text-base-content/60">
									Delivered {dateTime(o.delivered_on)}
									<Status value={o.payment_status} />
									{o.payment_status === "paid" ? <span>Paid {dateTime(o.paid_on)}</span> : <a className="underline" href="/agent/payments">Turn in {naira(o.amount_due)}</a>}
								</p>
							)}
						{o.delivery_status === "pending" && (
							<div className="mt-4 flex flex-wrap gap-2">
								<button className="btn btn-success btn-sm" onClick={() => void deliver(o)}><Icon name="check" className="size-4" /> Delivered</button>
								<button className="btn btn-error btn-sm" onClick={() => void failIt(o)}>Couldn’t deliver</button>
								<button className="btn btn-ghost btn-sm" onClick={() => setNote(o)}>Add a note</button>
							</div>
						)}
					</article>
				))}
				{list.data && !list.data.rows.length && <div className="card-box p-10 text-center"><p className="font-medium">{find || payment ? "No orders match" : status === "pending" ? "Nothing to deliver right now" : "Nothing here"}</p><p className="text-sm text-base-content/60">{find || payment ? "Try another search, or clear the filter." : status === "pending" ? "New orders from the office show up here." : ""}</p></div>}
				{list.error && <p className="text-error">{list.error}</p>}
			</div>
			{list.data && <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} />}
			{note && <NoteDialog o={note} onClose={() => setNote(undefined)} onDone={refresh} />}
		</>
	);
}

function NoteDialog({ o, onClose, onDone }: { o: Order; onClose: () => void; onDone: () => void }) {
	const [text, setText] = useState(o.agent_note ?? "");
	const save = async () => { try { await post(`/agent/orders/${o.id}/note`, { note: text }); toast.success("Note saved"); onDone(); onClose(); } catch (e) { fail(e); } };
	return <Modal title={`Note on ${o.fullname}’s order`} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={text === (o.agent_note ?? "")} onClick={() => void save()}>Save</button></>}><textarea className="textarea w-full" rows={4} value={text} onChange={(e) => setText(e.target.value)} placeholder="Customer asked me to come back after 4pm…" /></Modal>;
}
