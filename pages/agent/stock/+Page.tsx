import { useState } from "react";
import { download, get, post } from "@/api/client";
import { useSubjects } from "@/ui/books";
import { dateTime, KIND, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, Field, PageHeader, Pager, Status } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import type { Entry } from "@/ui/stockDialogs";
import { fail, toast } from "@/ui/toast";

interface Summary { holdings: Record<string, number>; sold_direct: number; last_count: { status: string; at: string } | null }
interface Count { id: string; created_at: string; variance: Record<string, number>; status: string; note: string; review_note: string | null }

export default function MyStock() {
	useTitle("My stock");
	const [page, setPage] = useState(1);
	const summary = useQuery(() => get<Summary>("/agent/summary"), []);
	const ledger = useQuery(() => get<{ rows: Entry[]; total: number; per_page: number }>(`/agent/ledger?page=${page}&per_page=20`), [page]);
	const counts = useQuery(() => get<Count[]>("/agent/counts"), []);
	const [selling, setSelling] = useState(false);
	const [counting, setCounting] = useState(false);
	const refresh = () => { summary.reload(); ledger.reload(); counts.reload(); };
	const h = summary.data?.holdings ?? {};
	const total = Object.values(h).reduce((a, n) => a + n, 0);
	return (
		<>
			<PageHeader title="My stock" actions={<button className="btn btn-sm" onClick={() => download("/agent/export/ledger.csv", "my-stock.csv").catch(fail)}><Icon name="download" className="size-4" /> My records</button>}>
				The books the office has given you, less what you delivered, sold or returned.
			</PageHeader>
			<section className="hero-panel arrive p-7">
				<p className="text-sm font-semibold opacity-70">Books on you</p>
				<p className="disp mt-1 text-7xl leading-[0.95]">{num(total)}</p>
				<div className="mt-5 flex flex-wrap gap-2">
					<button className="btn btn-sm" onClick={() => setCounting(true)}>Count my stock</button>
					<button className="btn btn-sm btn-ghost" onClick={() => setSelling(true)}>I sold some books</button>
				</div>
			</section>
			<Card title="By book">
				{Object.keys(h).length ? <ul className="grid gap-2 sm:grid-cols-2">{Object.entries(h).map(([s, n]) => <li key={s} className="flex justify-between rounded-box bg-base-200 px-4 py-2 text-sm"><span>{s}</span><span className={`font-semibold tabular-nums ${n < 0 ? "text-error" : ""}`}>{n}</span></li>)}</ul> : <p className="text-sm text-base-content/60">You have no books on record. The office issues them to you.</p>}
				{Object.values(h).some((n) => n < 0) && <p className="mt-3 text-sm text-error">A negative number means more went out than was issued. Tell the office.</p>}
			</Card>
			<Card title="Stock checks" subtitle="Counts you sent in. A difference from the office’s record is looked at by the office.">
				{counts.data?.length ? <ul className="flex flex-col divide-y divide-base-300/50">{counts.data.map((c) => <li key={c.id} className="flex flex-wrap items-center justify-between gap-2 py-2 text-sm"><span>{dateTime(c.created_at)} · {Object.keys(c.variance).length ? Object.entries(c.variance).map(([s, n]) => `${s} ${n > 0 ? "+" : ""}${n}`).join(", ") : "matched"}</span><Status value={c.status} /></li>)}</ul> : <p className="text-sm text-base-content/60">No checks yet. Count your stock now and then so the record stays honest.</p>}
			</Card>
			<Card title="Every movement" pad={false}>
				<table className="table table-sm">
					<thead><tr><th>When</th><th>What</th><th>Book</th><th>Change</th><th>Detail</th></tr></thead>
					<tbody>
						{ledger.data?.rows.map((e) => (
							<tr key={e.id} className={e.voided_at ? "opacity-50" : ""}>
								<td data-label="When">{dateTime(e.created_at)}</td>
								<td data-label="What">{KIND[e.kind] ?? e.kind}{e.voided_at && " (voided)"}</td>
								<td data-label="Book">{e.subject}</td>
								<td data-label="Change" className={`font-semibold tabular-nums ${e.qty < 0 ? "text-error" : "text-success"}`}>{e.qty > 0 ? "+" : ""}{e.qty}</td>
								<td data-label="Detail">{[e.party && `to ${e.party}`, e.note].filter(Boolean).join(" · ")}</td>
							</tr>
						))}
						{ledger.data && !ledger.data.rows.length && <tr><td colSpan={5} data-full className="py-8 text-center">Nothing yet</td></tr>}
					</tbody>
				</table>
			</Card>
			{ledger.data && <Pager page={page} perPage={ledger.data.per_page} total={ledger.data.total} onPage={setPage} />}
			{selling && <SaleDialog onClose={() => setSelling(false)} onDone={refresh} />}
			{counting && <CountDialog onClose={() => setCounting(false)} onDone={refresh} />}
		</>
	);
}

function SaleDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
	const subjects = useSubjects("/agent/subjects");
	const [items, setItems] = useState<Record<string, number>>({});
	const [party, setParty] = useState("");
	const [amount, setAmount] = useState("");
	const [note, setNote] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try { await post("/agent/sales", { items, party, amount: amount ? Number(amount) : undefined, note }); toast.success("Sale recorded — your stock is updated"); onDone(); onClose(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	const picked = Object.values(items).some((n) => n > 0);
	return (
		<Modal wide title="Books I sold" onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !picked || !party.trim()} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Record sale</button></>}>
			<p className="text-sm text-base-content/70">Use this for books sold outside an order. Orders you deliver are recorded when you mark them delivered.</p>
			<SubjectCounts subjects={subjects} value={items} onChange={setItems} />
			<div className="grid gap-3 sm:grid-cols-2"><Field label="Who bought"><input className="input input-sm w-full" value={party} onChange={(e) => setParty(e.target.value)} /></Field><Field label="Money you took (₦)"><input type="number" className="input input-sm w-full" value={amount} onChange={(e) => setAmount(e.target.value)} /></Field></div>
			<Field label="Note (optional)"><input className="input input-sm w-full" value={note} onChange={(e) => setNote(e.target.value)} /></Field>
		</Modal>
	);
}

function CountDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
	const subjects = useSubjects("/agent/subjects");
	const [counted, setCounted] = useState<Record<string, number>>({});
	const [note, setNote] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			const r = await post<{ matches: boolean }>("/agent/counts", { counted: Object.fromEntries(Object.entries(counted).filter(([, n]) => n > 0)), note });
			r.matches ? toast.success("Your count matches the record. Thank you") : toast.info("Sent to the office — they’ll look at the difference");
			onDone();
			onClose();
		} catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal wide title="Count my stock" onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Send my count</button></>}>
			<p className="text-sm text-base-content/70">Count the books you actually have in hand and type each number. Leave a book blank if you have none. Include books that aren’t on your record.</p>
			<SubjectCounts subjects={subjects} value={counted} onChange={setCounted} />
			<Field label="Note (optional)"><input className="input input-sm w-full" value={note} onChange={(e) => setNote(e.target.value)} placeholder="Two copies got wet, left with a customer…" /></Field>
		</Modal>
	);
}

function SubjectCounts({ subjects, value, onChange }: { subjects: string[]; value: Record<string, number>; onChange: (v: Record<string, number>) => void }) {
	return (
		<div className="grid max-h-64 gap-x-4 gap-y-1 overflow-y-auto rounded-box border border-base-300 p-3 sm:grid-cols-2">
			{subjects.map((s) => (
				<label key={s} className="flex items-center justify-between gap-2 text-xs"><span>{s}</span><input type="number" min={0} className="input input-xs w-16" value={value[s] || ""} placeholder="0" onChange={(e) => onChange({ ...value, [s]: Math.max(0, Math.floor(Number(e.target.value) || 0)) })} /></label>
			))}
		</div>
	);
}
