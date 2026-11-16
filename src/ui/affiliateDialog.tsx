import { useState } from "react";
import { post, put } from "@/api/client";
import { changed } from "@/ui/hooks";
import { Field } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

export interface AffiliateRow {
	id: string;
	fullname: string;
	phone: string;
	email: string | null;
	source_list: string[];
	slug: string | null;
	site_status: string | null;
	orders: number;
	delivered: number;
	earned: number;
	accounts: number;
}

export function AffiliateDialog({ affiliate, onClose, onDone }: { affiliate?: { id: string; fullname: string; phone: string; email: string | null; source_list: string[] }; onClose: () => void; onDone: () => void }) {
	const [init] = useState({ fullname: affiliate?.fullname ?? "", phone: affiliate?.phone ?? "", email: affiliate?.email ?? "", sources: (affiliate?.source_list ?? []).join(", ") });
	const [f, setF] = useState(init);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		const body = { fullname: f.fullname, phone: f.phone, email: f.email, source_list: f.sources.split(",").map((s) => s.trim()).filter(Boolean) };
		try {
			await (affiliate ? put(`/api/affiliates/${affiliate.id}`, body) : post("/api/affiliates", body));
			toast.success(affiliate ? "Affiliate saved" : "Affiliate added");
			onDone();
			onClose();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Modal title={affiliate ? "Edit affiliate" : "Add affiliate"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.fullname || !f.phone || (!!affiliate && !changed(f, init))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<Field label="Name"><input className="input input-sm w-full" value={f.fullname} onChange={(e) => setF({ ...f, fullname: e.target.value })} /></Field>
			<Field label="Phone"><input className="input input-sm w-full" value={f.phone} onChange={(e) => setF({ ...f, phone: e.target.value })} /></Field>
			<Field label="Email (optional)"><input type="email" className="input input-sm w-full" value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /></Field>
			<Field label="Order sources" hint="The names their orders arrive under, separated by commas (see Settings → Order sources). Their store’s own name is added automatically."><input className="input input-sm w-full" value={f.sources} onChange={(e) => setF({ ...f, sources: e.target.value })} /></Field>
		</Modal>
	);
}
