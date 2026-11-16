import { useState } from "react";
import { post } from "@/api/client";
import { useSubjects } from "./books";
import { Combobox } from "./combobox";
import { confirmAction } from "./confirm";
import { dateTime, KIND } from "./format";
import { Field } from "./kit";
import { Modal } from "./modal";
import { fail, toast } from "./toast";

export interface Entry {
	id: string;
	agent_id: string;
	agent: string;
	kind: string;
	subject: string;
	qty: number;
	order_id: string | null;
	amount: number | null;
	party: string;
	note: string;
	actor_kind: string;
	actor_name: string;
	created_at: string;
	voided_at: string | null;
	void_reason: string | null;
}

/** Issue books to an agent, take books back, correct the record, or log a direct sale. */
export function EntryDialog({ agents, agentId, onClose, onDone }: { agents?: { id: string; fullname: string }[]; agentId?: string; onClose: () => void; onDone: () => void }) {
	const subjects = useSubjects("/api/stock/subjects");
	const [agent, setAgent] = useState(agentId ?? "");
	const [kind, setKind] = useState("issued");
	const [subject, setSubject] = useState("");
	const [qty, setQty] = useState(1);
	const [amount, setAmount] = useState("");
	const [party, setParty] = useState("");
	const [note, setNote] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			await post("/api/stock/entries", { agent_id: agent, kind, subject, qty, amount: amount ? Number(amount) : undefined, party, note });
			toast.success("Recorded in the ledger");
			onDone();
			onClose();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	const adj = kind === "adjustment";
	return (
		<Modal
			title="Record stock movement"
			onClose={onClose}
			actions={
				<>
					<button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button>
					<button className="btn btn-primary btn-sm" disabled={busy || !agent || !subject || !qty || (adj && !note.trim())} onClick={() => void save()}>
						{busy && <span className="loading loading-spinner loading-xs" />}Record
					</button>
				</>
			}
		>
			{!agentId && (
				<Field label="Agent">
					<Combobox className="w-full" ariaLabel="Agent" placeholder="Search agents…" value={agent} onChange={setAgent} options={(agents ?? []).map((a) => ({ value: a.id, label: a.fullname }))} />
				</Field>
			)}
			<Field label="What happened">
				<select className="select select-sm w-full" value={kind} onChange={(e) => setKind(e.target.value)}>
					<option value="issued">Books issued to the agent</option>
					<option value="returned">Books returned to the office</option>
					<option value="direct_sale">Books sold directly by the agent</option>
					<option value="adjustment">Correction to the record</option>
				</select>
			</Field>
			<div className="grid grid-cols-3 gap-3">
				<div className="col-span-2">
					<Field label="Book">
						<select className="select select-sm w-full" value={subject} onChange={(e) => setSubject(e.target.value)}>
							<option value="">Choose…</option>
							{subjects.map((s) => <option key={s}>{s}</option>)}
						</select>
					</Field>
				</div>
				<Field label="How many" hint={adj ? "Negative takes books off." : undefined}>
					<input type="number" className="input input-sm w-full" value={qty} onChange={(e) => setQty(Math.trunc(Number(e.target.value)))} />
				</Field>
			</div>
			{kind === "direct_sale" && (
				<div className="grid grid-cols-2 gap-3">
					<Field label="Sold to"><input className="input input-sm w-full" value={party} onChange={(e) => setParty(e.target.value)} /></Field>
					<Field label="Money taken (₦)"><input type="number" className="input input-sm w-full" value={amount} onChange={(e) => setAmount(e.target.value)} /></Field>
				</div>
			)}
			<Field label={adj ? "Reason (required)" : "Note"}>
				<input className="input input-sm w-full" value={note} onChange={(e) => setNote(e.target.value)} />
			</Field>
		</Modal>
	);
}

/** The ledger as a table body; voiding needs a reason. */
export function LedgerRows({ rows, onChanged, canWrite, withAgent }: { rows: Entry[]; onChanged: () => void; canWrite: boolean; withAgent?: boolean }) {
	const voidIt = async (e: Entry) => {
		const r = await confirmAction({ title: "Void this line?", message: `${KIND[e.kind] ?? e.kind}: ${e.subject} ${e.qty > 0 ? "+" : ""}${e.qty}. The line stays on record, marked voided.`, confirmText: "Void line", destructive: true, reason: { label: "Why is it wrong?" } });
		if (!r) return;
		try {
			await post(`/api/stock/entries/${e.id}/void`, { reason: r.reason });
			toast.success("Line voided");
			onChanged();
		} catch (err) {
			fail(err);
		}
	};
	return (
		<>
			{rows.map((e) => (
				<tr key={e.id} className={e.voided_at ? "opacity-50" : ""}>
					<td data-label="When">{dateTime(e.created_at)}</td>
					{withAgent && <td data-label="Agent">{e.agent}</td>}
					<td data-label="What">{KIND[e.kind] ?? e.kind}{e.voided_at && <span className="badge badge-xs badge-ghost ml-2">voided</span>}</td>
					<td data-label="Book">{e.subject}</td>
					<td data-label="Change" className={`tabular-nums font-semibold ${e.qty < 0 ? "text-error" : "text-success"}`}>{e.qty > 0 ? "+" : ""}{e.qty}</td>
					<td data-label="Detail" className="max-w-64 truncate">{[e.party && `to ${e.party}`, e.amount != null && `₦${e.amount}`, e.note, e.void_reason && `voided: ${e.void_reason}`].filter(Boolean).join(" · ")}</td>
					<td data-label="By">{e.actor_name}</td>
					<td data-actions>{canWrite && !e.voided_at && e.kind !== "delivered" && <button className="btn btn-ghost btn-xs text-error" onClick={() => void voidIt(e)}>Void</button>}</td>
				</tr>
			))}
		</>
	);
}
