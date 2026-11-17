import { useState } from "react";
import { post, put } from "@/api/client";
import { changed } from "@/ui/hooks";
import { Field } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { STATES } from "@/ui/states";
import { fail, toast } from "@/ui/toast";

export interface AgentRow {
	id: string;
	fullname: string;
	phone: string;
	email: string | null;
	state: string;
	held: number;
	pending: number;
	delivered: number;
	failed: number;
	open_counts: number;
	owed: number;
	login_email: string | null;
	login_status: string | null;
	last_login_at: string | null;
}

export function AgentDialog({ agent, onClose, onDone }: { agent?: Pick<AgentRow, "id" | "fullname" | "phone" | "email" | "state">; onClose: () => void; onDone: () => void }) {
	const [init] = useState({ fullname: agent?.fullname ?? "", phone: agent?.phone ?? "", email: agent?.email ?? "", state: agent?.state ?? "" });
	const [f, setF] = useState(init);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			await (agent ? put(`/api/agents/${agent.id}`, f) : post("/api/agents", f));
			toast.success(agent ? "Agent saved" : "Agent added");
			onDone();
			onClose();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Modal title={agent ? "Edit agent" : "Add agent"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.fullname || !f.phone || !f.state || (!!agent && !changed(f, init))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<Field label="Full name"><input className="input input-sm w-full" value={f.fullname} onChange={(e) => setF({ ...f, fullname: e.target.value })} /></Field>
			<Field label="Phone"><input className="input input-sm w-full" value={f.phone} onChange={(e) => setF({ ...f, phone: e.target.value })} placeholder="0803 123 4567" /></Field>
			<Field label="Email (optional)"><input className="input input-sm w-full" type="email" value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /></Field>
			<Field label="State">
				<select className="select select-sm w-full" value={f.state} onChange={(e) => setF({ ...f, state: e.target.value })}>
					<option value="">Choose…</option>
					{STATES.map((s) => <option key={s}>{s}</option>)}
				</select>
			</Field>
		</Modal>
	);
}
