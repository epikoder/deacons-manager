import { useEffect, useState } from "react";
import { download, get, qs } from "@/api/client";
import { dateTime, naira } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { PageHeader, Pager, Status, TableState } from "@/ui/kit";
import { fail } from "@/ui/toast";

interface Order { id: string; number: string; source: string; fullname: string | null; phone: string | null; state: string; item: string; order_amount: number; delivery_status: string; delivered_on: string | null; created_at: string | null; earning: number | null }

export default function Orders() {
	useTitle("Orders");
	const [status, setStatus] = useState("");
	const [q, setQ] = useState("");
	const [page, setPage] = useState(1);
	const dq = useDebounced(q);
	useEffect(() => setPage(1), [status, dq]);
	const list = useQuery(() => get<{ rows: Order[]; total: number; per_page: number }>(`/affiliate/orders${qs({ status, q: dq, page, per_page: 25 })}`), [status, dq, page]);
	return (
		<>
			<PageHeader title="Orders" actions={<button className="btn btn-sm" onClick={() => download("/affiliate/export/orders.csv", "my-orders.csv").catch(fail)}><Icon name="download" className="size-4" /> Export</button>}>Every order that came through your sites.</PageHeader>
			<div className="flex flex-wrap gap-2">
				<div role="tablist" className="tabs tabs-box">{[["", "All"], ["pending", "Pending"], ["delivered", "Delivered"], ["failed", "Failed"]].map(([k, l]) => <button key={l} role="tab" className={`tab ${status === k ? "tab-active" : ""}`} onClick={() => setStatus(k!)}>{l}</button>)}</div>
				<label className="input input-sm w-full max-w-xs"><Icon name="search" className="size-4 opacity-60" /><input placeholder="Customer or order no…" value={q} onChange={(e) => setQ(e.target.value)} /></label>
			</div>
			<div>
				<table className="table table-sm">
					<thead><tr><th>Order</th><th>Customer</th><th>State</th><th>Item</th><th>Amount</th><th>Status</th><th>Earned</th><th>Placed</th></tr></thead>
					<tbody>
						{list.data?.rows.map((o) => (
							<tr key={o.id}>
								<td data-primary data-label="Order" className="font-medium">{o.source} · {o.number}</td>
								<td data-label="Customer">{o.fullname}<div className="text-base-content/60">{o.phone}</div></td>
								<td data-label="State">{o.state}</td>
								<td data-label="Item">{o.item}</td>
								<td data-label="Amount">{naira(o.order_amount)}</td>
								<td data-label="Status"><Status value={o.delivery_status} /></td>
								<td data-label="Earned" className="font-semibold">{o.earning != null ? naira(o.earning) : "—"}</td>
								<td data-label="Placed">{dateTime(o.created_at)}</td>
							</tr>
						))}
						<TableState loading={list.loading} error={list.error} empty={!list.data?.rows.length} cols={8} emptyText="No orders yet" onRetry={list.reload} />
					</tbody>
				</table>
			</div>
			{list.data && <Pager page={page} perPage={list.data.per_page} total={list.data.total} onPage={setPage} />}
		</>
	);
}
