import { useState } from "react";
import { download, get, qs } from "@/api/client";
import { useCan } from "@/api/session";
import { ago, naira, num } from "@/ui/format";
import { useDebounced, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { PageHeader, TableState } from "@/ui/kit";
import { AgentDialog, type AgentRow } from "@/ui/agentDialog";
import { STATES } from "@/ui/states";
import { fail } from "@/ui/toast";

export default function Agents() {
	useTitle("Agents");
	const can = useCan();
	const [q, setQ] = useState("");
	const [state, setState] = useState("");
	const [adding, setAdding] = useState(false);
	const dq = useDebounced(q);
	const list = useQuery(() => get<AgentRow[]>(`/api/agents${qs({ q: dq, state })}`), [dq, state]);
	return (
		<>
			<PageHeader
				title="Agents"
				actions={
					<>
						{can("exports") && (
							<button className="btn btn-sm" onClick={() => download("/api/exports/agents.csv", "agents.csv").catch(fail)}>
								<Icon name="download" className="size-4" /> Export
							</button>
						)}
						{can("agents", true) && (
							<button className="btn btn-primary btn-sm" onClick={() => setAdding(true)}>
								<Icon name="plus" className="size-4" /> Add agent
							</button>
						)}
					</>
				}
			>
				The people who deliver books. Each one signs in to their own portal to mark deliveries and count their stock.
			</PageHeader>
			<div className="flex flex-wrap gap-2">
				<label className="input input-sm w-full max-w-xs">
					<Icon name="search" className="size-4 opacity-60" />
					<input placeholder="Name, phone or email…" value={q} onChange={(e) => setQ(e.target.value)} />
				</label>
				<select className="select select-sm w-44" value={state} onChange={(e) => setState(e.target.value)} aria-label="State">
					<option value="">All states</option>
					{STATES.map((s) => <option key={s}>{s}</option>)}
				</select>
			</div>
			<div>
				<table className="table table-sm">
					<thead>
						<tr><th>Agent</th><th>State</th><th>Books held</th><th>Open orders</th><th>Delivered</th><th>Failed</th><th>Owes</th><th>Stock check</th><th>Portal</th></tr>
					</thead>
					<tbody>
						{list.data?.map((a) => (
							<tr key={a.id} className="cursor-pointer" onClick={() => (window.location.href = `/agents/${a.id}`)}>
								<td data-primary data-label="Agent" className="font-medium">
									<a href={`/agents/${a.id}`} onClick={(e) => e.stopPropagation()}>{a.fullname}</a>
									<div className="font-normal text-base-content/60">{a.phone}</div>
								</td>
								<td data-label="State">{a.state}</td>
								<td data-label="Books held" className={`tabular-nums ${a.held < 0 ? "font-semibold text-error" : ""}`}>{num(a.held)}</td>
								<td data-label="Open orders">{num(a.pending)}</td>
								<td data-label="Delivered">{num(a.delivered)}</td>
								<td data-label="Failed">{num(a.failed)}</td>
								<td data-label="Owes" className={`tabular-nums ${a.owed > 0 ? "font-semibold" : "text-base-content/50"}`}>{a.owed > 0 ? naira(a.owed) : "—"}</td>
								<td data-label="Stock check">{a.open_counts ? <span className="badge badge-sm badge-warning">{a.open_counts} to review</span> : <span className="text-base-content/50">—</span>}</td>
								<td data-label="Portal">
									{a.login_status ? <span className={`badge badge-sm ${a.login_status === "active" ? "badge-success" : "badge-ghost"}`}>{a.login_status === "active" ? `Active · ${ago(a.last_login_at)}` : "Disabled"}</span> : <span className="text-base-content/50">No login</span>}
								</td>
							</tr>
						))}
						<TableState loading={list.loading} error={list.error} empty={!list.data?.length} cols={9} emptyText="No agents match" hint="Add the people who deliver books." onRetry={list.reload} />
					</tbody>
				</table>
			</div>
			{adding && <AgentDialog onClose={() => setAdding(false)} onDone={list.reload} />}
		</>
	);
}
