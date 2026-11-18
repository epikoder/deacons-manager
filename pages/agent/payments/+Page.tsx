import { useEffect, useMemo, useState } from "react";
import { get, post } from "@/api/client";
import { confirmAction } from "@/ui/confirm";
import { date, dateTime, METHOD, naira, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Card, PageHeader, Pager, Status, TableState, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { openCheckout } from "@/ui/paystack";
import { fail, toast } from "@/ui/toast";

interface DueOrder { id: string; number: string; fullname: string | null; state: string; order_amount: number; delivery_cost: number; pay_set: boolean; amount: number; delivered_on: string | null; payment_status: "unpaid" | "processing"; payment_id: string | null }
interface Money { owed: number; owed_orders: number; processing: number; processing_orders: number; paid: number; paid_orders: number; last_paid_on: string | null; oldest_unpaid: string | null }
interface Payment { id: string; reference: string; method: string; status: string; amount: number; order_count: number; created_at: string; paid_at: string | null; note: string }
interface Due { orders: DueOrder[]; money: Money; open: Payment | null; online: boolean }
interface Started { id: string; reference: string; access_code: string; amount: number; order_count: number }
interface Detail { payment: Payment; orders: { id: string; number: string; fullname: string | null; state: string; order_amount: number; delivery_cost: number; amount: number }[] }

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export default function Payments() {
	useTitle("Payments");
	const due = useQuery(() => get<Due>("/agent/payments/due"), []);
	const [page, setPage] = useState(1);
	const history = useQuery(() => get<{ rows: Payment[]; total: number; per_page: number }>(`/agent/payments?page=${page}&per_page=10`), [page]);
	const [picked, setPicked] = useState<Set<string>>(new Set());
	const [find, setFind] = useState("");
	const [busy, setBusy] = useState(false);
	const [shown, setShown] = useState<string>();
	const d = due.data;
	const refresh = () => { due.reload(); history.reload(); };

	const rows = useMemo(() => {
		const n = find.trim().toLowerCase();
		return (d?.orders ?? []).filter((o) => !n || `${o.number} ${o.fullname ?? ""} ${o.state}`.toLowerCase().includes(n));
	}, [d, find]);
	const payable = rows.filter((o) => o.payment_status === "unpaid" && o.pay_set);
	const waiting = (d?.orders ?? []).filter((o) => o.payment_status === "unpaid" && !o.pay_set).length;
	const total = (d?.orders ?? []).filter((o) => picked.has(o.id)).reduce((n, o) => n + o.amount, 0);
	const allOn = payable.length > 0 && payable.every((o) => picked.has(o.id));

	// While a payment is open the page keeps up with it, so it turns "paid" without a refresh.
	useEffect(() => {
		if (!d?.open) return;
		const t = setInterval(refresh, 15000);
		return () => clearInterval(t);
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [d?.open?.id]);

	const toggle = (id: string) => setPicked((p) => { const n = new Set(p); n.has(id) ? n.delete(id) : n.add(id); return n; });
	const toggleAll = () => setPicked(allOn ? new Set() : new Set(payable.map((o) => o.id)));

	/** Asks the server whether the money arrived (it asks Paystack itself) and says what became of it. */
	const settle = async (id: string) => {
		try {
			for (let i = 0; i < 5; i++) {
				const r = await post<Detail>(`/agent/payments/${id}/verify`);
				if (r.payment.status === "success") {
					toast.success(`Received ${naira(r.payment.amount)} for ${num(r.payment.order_count)} order${r.payment.order_count === 1 ? "" : "s"}. Thank you`);
					return;
				}
				if (r.payment.status !== "pending") {
					toast.error("That payment didn’t go through. Your orders are still to be turned in.");
					return;
				}
				await sleep(2500);
			}
			toast.info("Paystack hasn’t confirmed it yet. This page updates by itself when it does.");
		} catch (e) {
			fail(e);
		} finally {
			refresh();
		}
	};

	const checkout = async (s: { id: string; access_code: string }) => {
		await openCheckout(s.access_code, {
			onSuccess: () => void settle(s.id),
			onCancel: () => { toast.info("Payment not finished. Continue it or cancel it from the notice above."); refresh(); },
			onError: (e) => { fail(new Error(typeof e === "string" ? e : e.message ?? "Paystack couldn’t open")); refresh(); },
		});
	};

	const pay = async () => {
		setBusy(true);
		try {
			const s = await post<Started>("/agent/payments", { order_ids: [...picked] });
			setPicked(new Set());
			refresh();
			await checkout(s);
		} catch (e) {
			fail(e);
			refresh();
		} finally {
			setBusy(false);
		}
	};

	const resume = async (id: string) => {
		setBusy(true);
		try {
			const s = await post<Started>(`/agent/payments/${id}/resume`);
			await checkout(s);
		} catch (e) {
			fail(e);
			refresh();
		} finally {
			setBusy(false);
		}
	};

	const cancel = async (id: string) => {
		if (!(await confirmAction({ title: "Cancel this payment?", message: "Nothing is charged. The orders go back to the list so you can choose them again.", confirmText: "Cancel payment", destructive: true }))) return;
		try {
			const r = await post<Detail>(`/agent/payments/${id}/cancel`);
			r.payment.status === "success" ? toast.success("That payment had already gone through") : toast.info("Payment cancelled");
		} catch (e) {
			fail(e);
		} finally {
			refresh();
		}
	};

	return (
		<>
			<PageHeader title="Money to turn in">
				For each order you delivered, you turn in what the customer paid, less your delivery pay. Choose the orders you’re paying for and pay them together.
			</PageHeader>

			<div className="grid gap-4 sm:grid-cols-3">
				<Tile tone={1} shape="sq" label="To turn in" value={naira(d?.money.owed)} hint={`${num(d?.money.owed_orders)} order${d?.money.owed_orders === 1 ? "" : "s"}${d?.money.oldest_unpaid ? ` · oldest ${date(d.money.oldest_unpaid)}` : ""}`} />
				<Tile tone={5} shape="cd" label="Being paid" value={naira(d?.money.processing)} hint={`${num(d?.money.processing_orders)} order${d?.money.processing_orders === 1 ? "" : "s"} in a payment`} />
				<Tile tone={3} shape="di" label="Turned in" value={naira(d?.money.paid)} hint={d?.money.last_paid_on ? `last on ${date(d.money.last_paid_on)}` : "nothing yet"} />
			</div>

			{d?.open && (
				<div role="alert" className="alert alert-info alert-soft flex-wrap">
					<div className="flex-1">
						<p className="font-semibold">A payment of {naira(d.open.amount)} for {num(d.open.order_count)} order{d.open.order_count === 1 ? "" : "s"} is waiting</p>
						<p className="text-sm">Started {dateTime(d.open.created_at)}. Finish it, or cancel it to choose your orders again.</p>
					</div>
					<div className="flex gap-2">
						<button className="btn btn-sm btn-primary" disabled={busy} onClick={() => void resume(d.open!.id)}>Continue payment</button>
						<button className="btn btn-sm btn-ghost" disabled={busy} onClick={() => void cancel(d.open!.id)}>Cancel it</button>
					</div>
				</div>
			)}
			{waiting > 0 && <div role="alert" className="alert alert-soft"><span>{num(waiting)} order{waiting === 1 ? " is" : "s are"} waiting for the office to set your delivery pay. You can pay for {waiting === 1 ? "it" : "them"} once that is done.</span></div>}
			{d && !d.online && <div role="alert" className="alert alert-warning alert-soft"><span>Paying online isn’t switched on yet. Hand your money to the office; they will record it here.</span></div>}

			<Card title="Orders to turn in" subtitle="Tick the orders you’re paying for." pad={false} actions={<input className="input input-sm w-48" placeholder="Search orders…" aria-label="Search orders" value={find} onChange={(e) => setFind(e.target.value)} />}>
				<table className="table table-sm">
					<thead>
						<tr>
							<th className="w-10"><input type="checkbox" className="checkbox checkbox-sm" aria-label="Select all" checked={allOn} disabled={!payable.length} onChange={toggleAll} /></th>
							<th>Order</th><th>Customer</th><th>Delivered</th><th>Customer paid</th><th>Your pay</th><th>To turn in</th><th />
						</tr>
					</thead>
					<tbody>
						{rows.map((o) => {
							const locked = o.payment_status !== "unpaid" || !o.pay_set;
							return (
								<tr key={o.id} className={locked ? "opacity-60" : "cursor-pointer"} onClick={() => !locked && toggle(o.id)}>
									<td data-actions><input type="checkbox" className="checkbox checkbox-sm" aria-label={`Select order ${o.number}`} checked={picked.has(o.id)} disabled={locked} onChange={() => toggle(o.id)} onClick={(e) => e.stopPropagation()} /></td>
									<td data-primary data-label="Order" className="font-medium">{o.number}</td>
									<td data-label="Customer">{o.fullname}<div className="text-base-content/60">{o.state}</div></td>
									<td data-label="Delivered">{date(o.delivered_on)}</td>
									<td data-label="Customer paid">{naira(o.order_amount)}</td>
									<td data-label="Your pay">{!o.pay_set ? <span className="text-base-content/60">Not set</span> : o.delivery_cost ? `− ${naira(o.delivery_cost)}` : "—"}</td>
									<td data-label="To turn in" className="font-semibold tabular-nums">{o.pay_set ? naira(o.amount) : "—"}</td>
									<td data-actions>{o.payment_status !== "unpaid" ? <Status value="processing" /> : !o.pay_set ? <span className="badge badge-sm badge-ghost">Waiting for the office</span> : null}</td>
								</tr>
							);
						})}
						<TableState loading={due.loading} error={due.error} empty={!rows.length} cols={8} emptyText={find ? "No orders match" : "Nothing to turn in"} hint={find ? "" : "Orders you deliver show up here until their money is turned in."} onRetry={due.reload} />
					</tbody>
				</table>
			</Card>
			{picked.size > 0 && (
				<div className="card-box sticky bottom-20 z-10 flex flex-wrap items-center justify-between gap-3 px-6 py-3 shadow-lg sm:bottom-4">
					<p className="text-sm"><b>{num(picked.size)}</b> order{picked.size === 1 ? "" : "s"} · <b className="tabular-nums">{naira(total)}</b> to turn in</p>
					<div className="flex gap-2">
						<button className="btn btn-ghost btn-sm" onClick={() => setPicked(new Set())}>Clear</button>
						<button className="btn btn-primary btn-sm" disabled={busy || !d?.online} onClick={() => void pay()}>
							{busy && <span className="loading loading-spinner loading-xs" />}Pay {naira(total)}
						</button>
					</div>
				</div>
			)}


			<Card title="Payments you’ve made" pad={false}>
				<table className="table table-sm">
					<thead><tr><th>Date</th><th>Reference</th><th>Orders</th><th>Amount</th><th>How</th><th>Status</th></tr></thead>
					<tbody>
						{history.data?.rows.map((p) => (
							<tr key={p.id} className="cursor-pointer" onClick={() => setShown(p.id)}>
								<td data-primary data-label="Date">{dateTime(p.paid_at ?? p.created_at)}</td>
								<td data-label="Reference" className="font-mono text-xs">{p.reference}</td>
								<td data-label="Orders">{num(p.order_count)}</td>
								<td data-label="Amount" className="font-semibold tabular-nums">{naira(p.amount)}</td>
								<td data-label="How">{METHOD[p.method] ?? p.method}</td>
								<td data-label="Status"><Status value={p.status} /></td>
							</tr>
						))}
						<TableState loading={history.loading} error={history.error} empty={!history.data?.rows.length} cols={6} emptyText="No payments yet" onRetry={history.reload} />
					</tbody>
				</table>
			</Card>
			{history.data && <Pager page={page} perPage={history.data.per_page} total={history.data.total} onPage={setPage} />}
			{shown && <Receipt id={shown} onClose={() => setShown(undefined)} />}
		</>
	);
}

function Receipt({ id, onClose }: { id: string; onClose: () => void }) {
	const q = useQuery(() => get<Detail>(`/agent/payments/${id}`), [id]);
	const p = q.data?.payment;
	return (
		<Modal wide title="Payment" onClose={onClose} actions={<button className="btn btn-ghost btn-sm" onClick={onClose}>Close</button>}>
			{!p ? <div className="skeleton h-32 w-full" /> : (
				<>
					<dl className="kv">
						<dt>Reference</dt><dd className="font-mono text-xs">{p.reference}</dd>
						<dt>Amount</dt><dd className="font-semibold">{naira(p.amount)} for {num(p.order_count)} order{p.order_count === 1 ? "" : "s"}</dd>
						<dt>How</dt><dd>{METHOD[p.method] ?? p.method}</dd>
						<dt>Status</dt><dd><Status value={p.status} /></dd>
						<dt>{p.paid_at ? "Paid" : "Started"}</dt><dd>{dateTime(p.paid_at ?? p.created_at)}</dd>
						{p.note && (<><dt>Note</dt><dd>{p.note}</dd></>)}
					</dl>
					<table className="table table-sm">
						<thead><tr><th>Order</th><th>Customer</th><th>Customer paid</th><th>Your pay</th><th>Turned in</th></tr></thead>
						<tbody>
							{q.data!.orders.map((o) => (
								<tr key={o.id}>
									<td data-primary data-label="Order" className="font-medium">{o.number}</td>
									<td data-label="Customer">{o.fullname}</td>
									<td data-label="Customer paid">{naira(o.order_amount)}</td>
									<td data-label="Your pay">{o.delivery_cost ? `− ${naira(o.delivery_cost)}` : "—"}</td>
									<td data-label="Turned in" className="font-semibold tabular-nums">{naira(o.amount)}</td>
								</tr>
							))}
						</tbody>
					</table>
				</>
			)}
		</Modal>
	);
}
