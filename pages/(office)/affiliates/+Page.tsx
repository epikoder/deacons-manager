import { useState } from "react";
import { download, get } from "@/api/client";
import { useCan } from "@/api/session";
import { naira, num } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { PageHeader, TableState } from "@/ui/kit";
import { AffiliateDialog, type AffiliateRow } from "@/ui/affiliateDialog";
import { fail } from "@/ui/toast";

export default function Affiliates() {
	useTitle("Affiliates");
	const can = useCan();
	const [q, setQ] = useState("");
	const [adding, setAdding] = useState(false);
	const dq = useDebounced(q);
	const list = useQuery(() => get<AffiliateRow[]>(`/api/affiliates?q=${encodeURIComponent(dq)}`), [dq]);
	return (
		<>
			<PageHeader
				title="Affiliates"
				actions={
					<>
						{can("exports") && <button className="btn btn-sm" onClick={() => download("/api/exports/affiliates.csv", "affiliates.csv").catch(fail)}><Icon name="download" className="size-4" /> Export</button>}
						{can("exports") && <button className="btn btn-sm" onClick={() => download("/api/exports/earnings.csv", "earnings.csv").catch(fail)}><Icon name="download" className="size-4" /> Earnings by month</button>}
						{can("affiliates", true) && <button className="btn btn-primary btn-sm" onClick={() => setAdding(true)}><Icon name="plus" className="size-4" /> Add affiliate</button>}
					</>
				}
			>
				The resellers whose sites bring in orders. Their earnings follow one formula: what the customer paid, less the books, the office’s cut and the delivery.
			</PageHeader>
			<label className="input input-sm w-full max-w-xs"><Icon name="search" className="size-4 opacity-60" /><input placeholder="Name, phone, email or store…" value={q} onChange={(e) => setQ(e.target.value)} /></label>
			<div>
				<table className="table table-sm">
					<thead><tr><th>Affiliate</th><th>Order sources</th><th>Store</th><th>Orders</th><th>Delivered</th><th>Earned</th><th>Dashboard logins</th></tr></thead>
					<tbody>
						{list.data?.map((a) => (
							<tr key={a.id} className="cursor-pointer" onClick={() => (window.location.href = `/affiliates/${a.id}`)}>
								<td data-primary data-label="Affiliate" className="font-medium"><a href={`/affiliates/${a.id}`} onClick={(e) => e.stopPropagation()}>{a.fullname}</a><div className="font-normal text-base-content/60">{a.phone}</div></td>
								<td data-label="Order sources" className="max-w-56 truncate">{a.source_list.join(", ") || "—"}</td>
								<td data-label="Store">{a.slug ? <span className={`badge badge-sm ${a.site_status === "active" ? "badge-success" : "badge-ghost"}`}>{a.slug}</span> : <span className="text-base-content/50">None</span>}</td>
								<td data-label="Orders">{num(a.orders)}</td>
								<td data-label="Delivered">{num(a.delivered)}</td>
								<td data-label="Earned" className="font-semibold">{naira(a.earned)}</td>
								<td data-label="Logins">{a.accounts || "—"}</td>
							</tr>
						))}
						<TableState loading={list.loading} error={list.error} empty={!list.data?.length} cols={7} emptyText="No affiliates match" onRetry={list.reload} />
					</tbody>
				</table>
			</div>
			{adding && <AffiliateDialog onClose={() => setAdding(false)} onDone={list.reload} />}
		</>
	);
}
