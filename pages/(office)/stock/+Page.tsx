import { useEffect, useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { download, get, post, qs } from "@/api/client";
import { useCan } from "@/api/session";
import { confirmAction } from "@/ui/confirm";
import { dateTime, KIND, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, PageHeader, Pager, Status, TableState } from "@/ui/kit";
import { EntryDialog, LedgerRows, type Entry } from "@/ui/stockDialogs";
import { fail, toast } from "@/ui/toast";

interface Summary {
	agents: { id: string; name: string; state: string; holdings: Record<string, number>; total: number; negative: boolean; open_counts: number }[];
	totals: Record<string, number>;
}
interface Count {
	id: string;
	agent_id: string;
	agent: string;
	counted: Record<string, number>;
	expected: Record<string, number>;
	variance: Record<string, number>;
	note: string;
	status: string;
	created_at: string;
	reviewed_by: string | null;
	review_note: string | null;
}

export default function Stock() {
	useTitle("Stock");
	const can = useCan();
	const { urlParsed } = usePageContext();
	const [tab, setTab] = useState(urlParsed.search.tab === "differences" ? "differences" : "holdings");
	const [moving, setMoving] = useState(false);
	const summary = useQuery(() => get<Summary>("/api/stock/summary"), []);
	const write = can("stock", true);
	const open = summary.data?.agents.reduce((n, a) => n + a.open_counts, 0) ?? 0;

	return (
		<>
			<PageHeader
				title="Stock"
				actions={
					<>
						{can("exports") && <button className="btn btn-sm" onClick={() => download("/api/exports/stock-ledger.csv", "stock-ledger.csv").catch(fail)}><Icon name="download" className="size-4" /> Export ledger</button>}
						{write && <button className="btn btn-primary btn-sm" onClick={() => setMoving(true)}><Icon name="plus" className="size-4" /> Record stock</button>}
					</>
				}
			>
				Every book that leaves the office is on the ledger until it is delivered, sold or returned. A difference between what an agent says they hold and what the ledger says is reviewed here.
			</PageHeader>
			<div role="tablist" className="tabs tabs-box w-fit">
				{[["holdings", "Who holds what"], ["ledger", "Ledger"], ["differences", `Differences${open ? ` (${open})` : ""}`]].map(([k, l]) => (
					<button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k!)}>{l}</button>
				))}
			</div>
			{tab === "holdings" && <Holdings s={summary} />}
			{tab === "ledger" && <Ledger write={write} agents={summary.data?.agents ?? []} />}
			{tab === "differences" && <Differences write={write} onReviewed={summary.reload} />}
			{moving && <EntryDialog agents={summary.data?.agents.map((a) => ({ id: a.id, fullname: a.name }))} onClose={() => setMoving(false)} onDone={summary.reload} />}
		</>
	);
}

function Holdings({ s }: { s: ReturnType<typeof useQuery<Summary>> }) {
	const [find, setFind] = useState("");
	const [state, setState] = useState("");
	const [book, setBook] = useState("");
	const [level, setLevel] = useState<"" | "negative" | "counts" | "empty">("");
	const allBooks = Object.keys(s.data?.totals ?? {}).sort();
	const all = s.data?.agents ?? [];
	const states = [...new Set(all.map((a) => a.state).filter(Boolean))].sort();

	// Books narrow the columns; the other filters narrow the rows.
	const bn = book.trim().toLowerCase();
	const books = allBooks.filter((b) => !bn || b.toLowerCase().includes(bn));
	const fn = find.trim().toLowerCase();
	const rows = all.filter((a) => {
		if (fn && !`${a.name} ${a.state}`.toLowerCase().includes(fn)) return false;
		if (state && a.state !== state) return false;
		if (level === "negative" && !books.some((b) => (a.holdings[b] ?? 0) < 0)) return false;
		if (level === "counts" && !a.open_counts) return false;
		if (level === "empty" && books.some((b) => (a.holdings[b] ?? 0) > 0)) return false;
		return true;
	});
	const sum = (a: Summary["agents"][number]) => books.reduce((n, b) => n + (a.holdings[b] ?? 0), 0);
	const narrowed = rows.length !== all.length || books.length !== allBooks.length;
	const clear = () => (setFind(""), setState(""), setBook(""), setLevel(""));
	const filtered = !!(find || state || book || level);

	return (
		<>
			<div className="flex flex-wrap items-center gap-2">
				<input className="input input-sm w-56" placeholder="Search agent or state…" aria-label="Search agents" value={find} onChange={(e) => setFind(e.target.value)} />
				<select className="select select-sm w-40" aria-label="State" value={state} onChange={(e) => setState(e.target.value)}><option value="">All states</option>{states.map((x) => <option key={x}>{x}</option>)}</select>
				<input className="input input-sm w-56" placeholder="Show only books matching…" aria-label="Filter books" value={book} onChange={(e) => setBook(e.target.value)} />
				<select className="select select-sm w-52" aria-label="Show" value={level} onChange={(e) => setLevel(e.target.value as typeof level)}>
					<option value="">Every agent</option>
					<option value="negative">Holding negative stock</option>
					<option value="counts">With a difference to review</option>
					<option value="empty">Holding none of these books</option>
				</select>
				{filtered && <button className="btn btn-ghost btn-sm" onClick={clear}>Clear</button>}
				{s.data && <span className="text-xs text-base-content/60">{rows.length} of {all.length} agents · {books.length} of {allBooks.length} books</span>}
			</div>
			<div className="overflow-x-auto">
				<table className="table table-sm table-scroll">
					<thead><tr><th className="sticky left-0 z-10 bg-base-100">Agent</th><th>State</th>{books.map((b) => <th key={b}>{b}</th>)}<th>Total</th></tr></thead>
					<tbody>
						{rows.map((a) => (
							<tr key={a.id}>
								<td className="sticky left-0 z-10 bg-base-100 font-medium"><a href={`/agents/${a.id}`}>{a.name}</a></td>
								<td>{a.state}</td>
								{books.map((b) => <td key={b} className={`tabular-nums ${(a.holdings[b] ?? 0) < 0 ? "font-semibold text-error" : ""}`}>{a.holdings[b] ?? "·"}</td>)}
								<td className="font-semibold tabular-nums">{num(sum(a))}</td>
							</tr>
						))}
						<TableState loading={s.loading} error={s.error} empty={!rows.length} cols={books.length + 3} emptyText={all.length ? "No agents match these filters" : "No agents yet"} onRetry={s.reload} />
						{rows.length > 0 && (
							<tr className="font-semibold"><td className="sticky left-0 z-10 bg-base-100" colSpan={2}>{narrowed ? "Shown" : "All agents"}</td>{books.map((b) => <td key={b} className="tabular-nums">{num(rows.reduce((n, a) => n + (a.holdings[b] ?? 0), 0))}</td>)}<td className="tabular-nums">{num(rows.reduce((n, a) => n + sum(a), 0))}</td></tr>
						)}
					</tbody>
				</table>
			</div>
		</>
	);
}

function Ledger({ write, agents }: { write: boolean; agents: { id: string; name: string }[] }) {
	const [agent, setAgent] = useState("");
	const [kind, setKind] = useState("");
	const [from, setFrom] = useState("");
	const [to, setTo] = useState("");
	const [page, setPage] = useState(1);
	useEffect(() => setPage(1), [agent, kind, from, to]);
	const q = useQuery(() => get<{ rows: Entry[]; total: number; per_page: number }>(`/api/stock/entries${qs({ agent_id: agent, kind, from, to, page, per_page: 50 })}`), [agent, kind, from, to, page]);
	return (
		<>
			<div className="flex flex-wrap gap-2">
				<select className="select select-sm w-48" value={agent} onChange={(e) => setAgent(e.target.value)} aria-label="Agent"><option value="">All agents</option>{agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}</select>
				<select className="select select-sm w-44" value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Kind"><option value="">Everything</option>{Object.entries(KIND).map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
				<input type="date" className="input input-sm w-40" value={from} onChange={(e) => setFrom(e.target.value)} aria-label="From" />
				<input type="date" className="input input-sm w-40" value={to} onChange={(e) => setTo(e.target.value)} aria-label="To" />
			</div>
			<div>
				<table className="table table-sm">
					<thead><tr><th>When</th><th>Agent</th><th>What</th><th>Book</th><th>Change</th><th>Detail</th><th>By</th><th /></tr></thead>
					<tbody>
						<LedgerRows rows={q.data?.rows ?? []} withAgent canWrite={write} onChanged={q.reload} />
						<TableState loading={q.loading} error={q.error} empty={!q.data?.rows.length} cols={8} emptyText="No ledger lines match" onRetry={q.reload} />
					</tbody>
				</table>
			</div>
			{q.data && <Pager page={page} perPage={q.data.per_page} total={q.data.total} onPage={setPage} />}
		</>
	);
}

function Differences({ write, onReviewed }: { write: boolean; onReviewed: () => void }) {
	const [status, setStatus] = useState("open");
	const q = useQuery(() => get<{ rows: Count[] }>(`/api/stock/counts${qs({ status, per_page: 100 })}`), [status]);
	const review = async (c: Count, action: "accept" | "dismiss") => {
		const diff = Object.entries(c.variance).map(([s, n]) => `${s} ${n > 0 ? "+" : ""}${n}`).join(", ");
		const r = await confirmAction(
			action === "accept"
				? { title: `Correct ${c.agent}’s ledger to their count?`, message: `The ledger gets an adjustment for: ${diff}.`, confirmText: "Accept count", reason: { label: "Note (optional)", optional: true } }
				: { title: "Dismiss this difference?", message: "The ledger stays as it is. Say why the agent’s count is not being taken.", confirmText: "Dismiss", destructive: true, reason: { label: "Why?" } },
		);
		if (!r) return;
		try {
			await post(`/api/stock/counts/${c.id}/review`, { action, note: r.reason });
			toast.success(action === "accept" ? "Ledger corrected" : "Difference dismissed");
			q.reload();
			onReviewed();
		} catch (e) {
			fail(e);
		}
	};
	return (
		<>
			<div role="tablist" className="tabs tabs-box w-fit">
				{[["open", "Needs review"], ["accepted", "Accepted"], ["dismissed", "Dismissed"], ["", "All"]].map(([k, l]) => <button key={l} role="tab" className={`tab ${status === k ? "tab-active" : ""}`} onClick={() => setStatus(k!)}>{l}</button>)}
			</div>
			<div className="flex flex-col gap-4">
				{q.data?.rows.map((c) => (
					<Card key={c.id} title={c.agent} subtitle={dateTime(c.created_at)} actions={<Status value={c.status} />}>
						<div className="grid gap-4 sm:grid-cols-3">
							<List title="Agent says" v={c.counted} />
							<List title="Ledger says" v={c.expected} />
							<List title="Difference" v={c.variance} diff />
						</div>
						{c.note && <p className="mt-3 text-sm">“{c.note}”</p>}
						{c.reviewed_by && <p className="mt-2 text-xs text-base-content/60">Reviewed by {c.reviewed_by}{c.review_note ? `: ${c.review_note}` : ""}</p>}
						{write && c.status === "open" && (
							<div className="mt-4 flex gap-2"><button className="btn btn-primary btn-sm" onClick={() => void review(c, "accept")}>Accept count</button><button className="btn btn-sm btn-ghost" onClick={() => void review(c, "dismiss")}>Dismiss</button></div>
						)}
					</Card>
				))}
				{q.data && !q.data.rows.length && <div className="card-box p-10 text-center"><p className="font-medium">Nothing here</p><p className="text-sm text-base-content/60">No stock differences {status === "open" ? "waiting for review" : "match"}.</p></div>}
				{q.error && <p className="text-error">{q.error}</p>}
			</div>
		</>
	);
}

function List({ title, v, diff }: { title: string; v: Record<string, number>; diff?: boolean }) {
	const rows = Object.entries(v);
	return (
		<div>
			<p className="mb-1 text-xs font-semibold text-base-content/55">{title}</p>
			{rows.length ? <ul className="text-sm">{rows.map(([s, n]) => <li key={s} className="flex justify-between gap-3"><span>{s}</span><span className={`tabular-nums font-semibold ${diff ? (n < 0 ? "text-error" : "text-success") : ""}`}>{diff && n > 0 ? "+" : ""}{n}</span></li>)}</ul> : <p className="text-sm text-base-content/60">{diff ? "None" : "Nothing"}</p>}
		</div>
	);
}
