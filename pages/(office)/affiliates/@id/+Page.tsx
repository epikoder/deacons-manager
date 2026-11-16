import { useState } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { del, get, post } from "@/api/client";
import { navigate } from "vike/client/router";
import { useCan } from "@/api/session";
import { AffiliateDialog } from "@/ui/affiliateDialog";
import { confirmAction } from "@/ui/confirm";
import { Credentials } from "@/ui/credentials";
import { ago, naira, num } from "@/ui/format";
import { useQuery, useTitle } from "@/ui/hooks";
import { Bars, Card, Field, MonthChart, PageHeader, Status, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface Detail {
	affiliate: { id: string; fullname: string; phone: string; email: string | null; source_list: string[] };
	site: { slug: string; status: string } | null;
	accounts: { id: string; email: string; full_name: string; status: string; last_login_at: string | null }[];
	figures: {
		totals: { orders: number; pending: number; delivered: number; failed: number; revenue: number; earned: number; outstanding: number };
		months: { month: string; orders: number; delivered: number; earned: number }[];
		states: { state: string; region: string; orders: number; delivered: number }[];
	};
}

export default function AffiliatePage() {
	const id = usePageContext().routeParams.id!;
	const can = useCan();
	const q = useQuery(() => get<Detail>(`/api/affiliates/${id}`), [id]);
	const [editing, setEditing] = useState(false);
	const [adding, setAdding] = useState(false);
	const [shown, setShown] = useState<{ email: string; password: string }>();
	const d = q.data;
	useTitle(d?.affiliate.fullname ?? "Affiliate");
	if (!d) return <div className="skeleton h-64 w-full" />;
	const a = d.affiliate;
	const t = d.figures.totals;
	const write = can("affiliates", true);

	const toggle = async (acc: Detail["accounts"][number]) => {
		const next = acc.status === "active" ? "disabled" : "active";
		if (!(await confirmAction({ title: `${next === "disabled" ? "Disable" : "Enable"} ${acc.email}?`, message: next === "disabled" ? "They are signed out and can’t sign back in." : "They can sign in again.", confirmText: next === "disabled" ? "Disable" : "Enable", destructive: next === "disabled" }))) return;
		try { await post(`/api/affiliates/accounts/${acc.id}/status`, { status: next }); toast.success(`Login ${next}`); q.reload(); } catch (e) { fail(e); }
	};
	const reset = async (acc: Detail["accounts"][number]) => {
		if (!(await confirmAction({ title: `Reset ${acc.email}’s password?`, message: "They are signed out everywhere.", confirmText: "Reset password", destructive: true }))) return;
		try { const r = await post<{ password: string }>(`/api/affiliates/accounts/${acc.id}/reset-password`, {}); setShown({ email: acc.email, password: r.password }); } catch (e) { fail(e); }
	};
	const remove = async () => {
		if (!(await confirmAction({ title: `Delete ${a.fullname}?`, message: "Their store and dashboard logins are removed. Orders stay on record.", confirmText: "Delete affiliate", destructive: true }))) return;
		try { await del(`/api/affiliates/${id}`); toast.success("Affiliate deleted"); await navigate("/affiliates"); } catch (e) { fail(e); }
	};

	return (
		<>
			<a href="/affiliates" className="btn btn-ghost btn-sm w-fit -ml-2">← Affiliates</a>
			<PageHeader title={a.fullname} actions={write && <button className="btn btn-sm" onClick={() => setEditing(true)}>Edit</button>}>
				{a.phone}{a.email ? ` · ${a.email}` : ""}{d.site && <> · store <a className="link" href={`/storefronts/${a.id}`}>{d.site.slug}</a></>}
			</PageHeader>
			<div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
				<Tile tone={1} shape="sq" label="Orders" value={num(t.orders)} hint={`${num(t.pending)} pending`} />
				<Tile tone={3} shape="di" label="Delivered" value={num(t.delivered)} hint={`${naira(t.revenue)} revenue`} />
				<Tile tone={5} shape="cd" label="Earned" value={naira(t.earned)} hint="on delivered orders" />
				<Tile tone={2} shape="ci" label="Still to come" value={naira(t.outstanding)} hint="estimated, on pending orders" />
			</div>
			<div className="grid gap-5 lg:grid-cols-3">
				<div className="lg:col-span-2"><Card title="Last 12 months"><MonthChart months={d.figures.months} /></Card></div>
				<Card title="Top states"><Bars tone={3} rows={d.figures.states.slice(0, 7).map((s) => ({ label: s.state, value: s.orders, hint: `${s.delivered} delivered` }))} /></Card>
			</div>
			<Card title="Order sources" subtitle="Orders from these sites count as theirs.">
				<p className="text-sm">{a.source_list.length ? a.source_list.join(" · ") : "None yet"}</p>
			</Card>
			<Card title="Dashboard logins" subtitle="Where they see their orders and earnings and manage their store." actions={write && <button className="btn btn-sm btn-primary" onClick={() => setAdding(true)}>Add login</button>}>
				<ul className="flex flex-col divide-y divide-base-300/50">
					{d.accounts.map((c) => (
						<li key={c.id} className="flex flex-wrap items-center justify-between gap-2 py-3">
							<div><p className="font-medium">{c.email}</p><p className="text-xs text-base-content/60">{c.full_name || "—"} · last sign-in {ago(c.last_login_at)}</p></div>
							<div className="flex items-center gap-2"><Status value={c.status} />{write && <><button className="btn btn-xs" onClick={() => void reset(c)}>Reset password</button><button className="btn btn-xs" onClick={() => void toggle(c)}>{c.status === "active" ? "Disable" : "Enable"}</button></>}</div>
						</li>
					))}
					{!d.accounts.length && <li className="py-3 text-sm text-base-content/60">No one can sign in for this affiliate yet.</li>}
				</ul>
			</Card>
			{write && <div><button className="btn btn-ghost btn-sm text-error" onClick={() => void remove()}>Delete affiliate</button></div>}
			{editing && <AffiliateDialog affiliate={a} onClose={() => setEditing(false)} onDone={q.reload} />}
			{adding && <AddLogin id={id} defaultEmail={a.email ?? ""} defaultName={a.fullname} onClose={() => setAdding(false)} onDone={(r) => { q.reload(); setShown(r); }} />}
			{shown && <Credentials who={shown} onClose={() => setShown(undefined)} />}
		</>
	);
}

function AddLogin({ id, defaultEmail, defaultName, onClose, onDone }: { id: string; defaultEmail: string; defaultName: string; onClose: () => void; onDone: (r: { email: string; password: string }) => void }) {
	const [email, setEmail] = useState(defaultEmail);
	const [name, setName] = useState(defaultName);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try { onDone(await post(`/api/affiliates/${id}/accounts`, { email, full_name: name })); onClose(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal title="Add dashboard login" onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !email} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Create login</button></>}>
			<Field label="Name"><input className="input input-sm w-full" value={name} onChange={(e) => setName(e.target.value)} /></Field>
			<Field label="Email" hint="A password is made and shown once."><input type="email" className="input input-sm w-full" value={email} onChange={(e) => setEmail(e.target.value)} /></Field>
		</Modal>
	);
}
