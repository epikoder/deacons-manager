import { useEffect, useState } from "react";
import { get, qs } from "@/api/client";
import { dateTime } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { PageHeader, Pager, TableState } from "@/ui/kit";

interface Row { id: number; at: string; actor_kind: string; actor_name: string; action: string; entity: string; entity_id: string; detail: Record<string, unknown> }

export default function Activity() {
	useTitle("Activity log");
	const [actor, setActor] = useState("");
	const [entity, setEntity] = useState("");
	const [kind, setKind] = useState("");
	const [page, setPage] = useState(1);
	const da = useDebounced(actor);
	useEffect(() => setPage(1), [da, entity, kind]);
	const q = useQuery(() => get<{ rows: Row[]; total: number; per_page: number }>(`/api/audit${qs({ actor: da, entity, kind, page, per_page: 50 })}`), [da, entity, kind, page]);
	return (
		<>
			<PageHeader title="Activity log">Who changed what: office, agents, affiliates, storefront orders and website checks. Nothing here can be edited.</PageHeader>
			<div className="flex flex-wrap gap-2">
				<input className="input input-sm w-56" placeholder="Person…" value={actor} onChange={(e) => setActor(e.target.value)} />
				<select className="select select-sm w-40" value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Done by">
					<option value="">Anyone</option>
					{[["office", "Office"], ["agent", "Agents"], ["affiliate", "Affiliates"], ["storefront", "Storefront customers"], ["system", "The system"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}
				</select>
				<select className="select select-sm w-44" value={entity} onChange={(e) => setEntity(e.target.value)} aria-label="What">
					<option value="">Everything</option>
					{["order", "payment", "agent", "affiliate", "storefront", "product", "theme", "user", "role", "setting", "source", "export", "office", "agent_account"].map((e) => <option key={e}>{e}</option>)}
				</select>
			</div>
			<div>
				<table className="table table-sm">
					<thead><tr><th>When</th><th>Who</th><th>Did</th><th>To</th><th>Detail</th></tr></thead>
					<tbody>
						{q.data?.rows.map((r) => (
							<tr key={r.id}>
								<td data-label="When" className="whitespace-nowrap">{dateTime(r.at)}</td>
								<td data-label="Who">{r.actor_name}<span className="ml-2 badge badge-xs badge-ghost no-shape">{r.actor_kind}</span></td>
								<td data-label="Did" className="font-medium">{r.action.replace(/_/g, " ")}</td>
								<td data-label="To">{r.entity}{r.entity_id && <span className="ml-1 font-mono text-xs text-base-content/50">{typeof r.detail.slug === "string" ? r.detail.slug : r.entity_id.slice(0, 8)}</span>}</td>
								<td data-label="Detail" className="max-w-72 truncate font-mono text-xs text-base-content/70">{Object.keys(r.detail).length ? JSON.stringify(r.detail) : ""}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.rows.length} cols={5} emptyText="Nothing logged yet" onRetry={q.reload} />
					</tbody>
				</table>
			</div>
			{q.data && <Pager page={page} perPage={q.data.per_page} total={q.data.total} onPage={setPage} />}
		</>
	);
}
