import { useState } from "react";
import { del, get, post, put } from "@/api/client";
import { useCan, useSession } from "@/api/session";
import { confirmAction } from "@/ui/confirm";
import { Credentials } from "@/ui/credentials";
import { date } from "@/ui/format";
import { changed, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, Field, PageHeader, TableState } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface User { id: string; email: string; fname: string | null; lname: string | null; role_id: string | null; role: string | null; role_label: string | null; created_at: string; deleted_at: string | null }
interface Role { id: string; name: string; label: string; description: string; permissions: string[]; is_system: boolean; members: number }
interface Catalogue { areas: { key: string; label: string; description: string }[]; permissions: string[] }

export default function Team() {
	useTitle("Team");
	const [tab, setTab] = useState("users");
	const write = useCan()("team", true);
	return (
		<>
			<PageHeader title="Team">The office’s people and what each role may do. Only an owner can make owners, edit what a role may do, or reset someone’s password.</PageHeader>
			<div role="tablist" className="tabs tabs-box w-fit">
				{[["users", "People"], ["roles", "Roles"]].map(([k, l]) => <button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k!)}>{l}</button>)}
			</div>
			{tab === "users" ? <Users write={write} /> : <Roles write={write} />}
		</>
	);
}

function Users({ write }: { write: boolean }) {
	const me = useSession()?.user;
	const isOwner = me?.permissions?.includes("*");
	const q = useQuery(() => get<User[]>("/api/team/users"), []);
	const roles = useQuery(() => get<Role[]>("/api/team/roles"), []);
	const [edit, setEdit] = useState<User | "new">();
	const [shown, setShown] = useState<{ email: string; password: string }>();
	const name = (u: User) => [u.fname, u.lname].filter(Boolean).join(" ") || u.email;
	const remove = async (u: User) => {
		if (!(await confirmAction({ title: `Remove ${name(u)}?`, message: "They are signed out and can’t sign back in. You can restore them later.", confirmText: "Remove", destructive: true }))) return;
		try { await del(`/api/team/users/${u.id}`); toast.success("Person removed"); q.reload(); } catch (e) { fail(e); }
	};
	const restore = async (u: User) => {
		try { await post(`/api/team/users/${u.id}/restore`, {}); toast.success("Person restored"); q.reload(); } catch (e) { fail(e); }
	};
	const reset = async (u: User) => {
		if (!(await confirmAction({ title: `Reset ${name(u)}’s password?`, message: "They are signed out everywhere and get a new password you share with them.", confirmText: "Reset password", destructive: true }))) return;
		try { const r = await post<{ password: string }>(`/api/team/users/${u.id}/reset-password`, {}); setShown({ email: u.email, password: r.password }); } catch (e) { fail(e); }
	};
	return (
		<>
			{write && <div><button className="btn btn-primary btn-sm" onClick={() => setEdit("new")}><Icon name="plus" className="size-4" /> Add person</button></div>}
			<div>
				<table className="table table-sm">
					<thead><tr><th>Person</th><th>Role</th><th>Added</th><th /></tr></thead>
					<tbody>
						{q.data?.map((u) => (
							<tr key={u.id} className={u.deleted_at ? "opacity-50" : ""}>
								<td data-primary data-label="Person" className="font-medium">{name(u)}<div className="font-normal text-base-content/60">{u.email}</div></td>
								<td data-label="Role">{u.deleted_at ? <span className="badge badge-sm badge-ghost">Removed</span> : u.role_label ? <span className="badge badge-sm no-shape">{u.role_label}</span> : <span className="badge badge-sm badge-warning">No role</span>}</td>
								<td data-label="Added">{date(u.created_at)}</td>
								<td data-actions>
									{write && !u.deleted_at && <><button className="btn btn-xs" onClick={() => setEdit(u)}>Edit</button>{isOwner && <button className="btn btn-xs" onClick={() => void reset(u)}>Reset password</button>}{u.id !== me?.id && <button className="btn btn-ghost btn-xs text-error" onClick={() => void remove(u)}>Remove</button>}</>}
									{write && u.deleted_at && <button className="btn btn-xs" onClick={() => void restore(u)}>Restore</button>}
								</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.length} cols={4} emptyText="No one yet" onRetry={q.reload} />
					</tbody>
				</table>
			</div>
			{edit && <UserDialog u={edit === "new" ? undefined : edit} roles={roles.data ?? []} onClose={() => setEdit(undefined)} onDone={(r) => { q.reload(); if (r) setShown(r); }} />}
			{shown && <Credentials who={shown} onClose={() => setShown(undefined)} />}
		</>
	);
}

function UserDialog({ u, roles, onClose, onDone }: { u?: User; roles: Role[]; onClose: () => void; onDone: (r?: { email: string; password: string }) => void }) {
	const [init] = useState({ email: u?.email ?? "", fname: u?.fname ?? "", lname: u?.lname ?? "", role_id: u?.role_id ?? "" });
	const [f, setF] = useState(init);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			if (u) { await put(`/api/team/users/${u.id}`, f); toast.success("Saved — their session is refreshed"); onDone(); }
			else { const r = await post<{ email: string; password: string }>("/api/team/users", f); onDone(r); }
			onClose();
		} catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal title={u ? "Edit person" : "Add person"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.email || !f.role_id || (!!u && !changed(f, init))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<div className="grid grid-cols-2 gap-3"><Field label="First name"><input className="input input-sm w-full" value={f.fname} onChange={(e) => setF({ ...f, fname: e.target.value })} /></Field><Field label="Last name"><input className="input input-sm w-full" value={f.lname} onChange={(e) => setF({ ...f, lname: e.target.value })} /></Field></div>
			<Field label="Email" hint={u ? undefined : "A password is made and shown once."}><input type="email" className="input input-sm w-full" value={f.email} onChange={(e) => setF({ ...f, email: e.target.value })} /></Field>
			<Field label="Role"><select className="select select-sm w-full" value={f.role_id} onChange={(e) => setF({ ...f, role_id: e.target.value })}><option value="">Choose…</option>{roles.map((r) => <option key={r.id} value={r.id}>{r.label}</option>)}</select></Field>
		</Modal>
	);
}

function Roles({ write }: { write: boolean }) {
	const q = useQuery(() => get<Role[]>("/api/team/roles"), []);
	const cat = useQuery(() => get<Catalogue>("/api/team/permissions"), []);
	const [edit, setEdit] = useState<Role | "new">();
	const remove = async (r: Role) => {
		if (!(await confirmAction({ title: `Delete the ${r.label} role?`, message: "It must have no one in it.", confirmText: "Delete role", destructive: true }))) return;
		try { await del(`/api/team/roles/${r.id}`); toast.success("Role deleted"); q.reload(); } catch (e) { fail(e); }
	};
	return (
		<>
			{write && <div><button className="btn btn-primary btn-sm" onClick={() => setEdit("new")}><Icon name="plus" className="size-4" /> Add role</button></div>}
			<div className="grid gap-5 md:grid-cols-2">
				{q.data?.map((r) => (
					<Card key={r.id} title={r.label} subtitle={r.description || r.name} actions={<span className="badge badge-sm no-shape">{r.members} {r.members === 1 ? "person" : "people"}</span>}>
						<p className="mb-3 flex flex-wrap gap-1">{r.permissions.includes("*") ? <span className="badge badge-sm badge-info">Everything</span> : r.permissions.map((p) => <span key={p} className="badge badge-sm badge-ghost no-shape">{p}</span>)}</p>
						{write && !r.is_system && <div className="flex gap-2"><button className="btn btn-xs" onClick={() => setEdit(r)}>Edit</button><button className="btn btn-ghost btn-xs text-error" onClick={() => void remove(r)}>Delete</button></div>}
						{r.is_system && <p className="text-xs text-base-content/60">Built in. Make a new role to change what it can do.</p>}
					</Card>
				))}
			</div>
			{edit && cat.data && <RoleDialog r={edit === "new" ? undefined : edit} cat={cat.data} onClose={() => setEdit(undefined)} onDone={q.reload} />}
		</>
	);
}

function RoleDialog({ r, cat, onClose, onDone }: { r?: Role; cat: Catalogue; onClose: () => void; onDone: () => void }) {
	const [init] = useState({ name: r?.name ?? "", label: r?.label ?? "", description: r?.description ?? "" });
	const [f, setF] = useState(init);
	const level = (area: string) => (r?.permissions ?? []).includes(`${area}.write`) || (r?.permissions ?? []).includes(`${area}.*`) ? "write" : (r?.permissions ?? []).includes(`${area}.read`) ? "read" : "none";
	const [initLevels] = useState<Record<string, string>>(Object.fromEntries(cat.areas.map((a) => [a.key, level(a.key)])));
	const [levels, setLevels] = useState(initLevels);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		const permissions = Object.entries(levels).filter(([, l]) => l !== "none").map(([a, l]) => `${a}.${l}`);
		setBusy(true);
		try {
			await (r ? put(`/api/team/roles/${r.id}`, { ...f, permissions }) : post("/api/team/roles", { ...f, permissions }));
			toast.success("Role saved — people in it pick it up at once");
			onDone();
			onClose();
		} catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal wide title={r ? `Edit ${r.label}` : "Add role"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.label || (!!r && !changed({ f, levels }, { f: init, levels: initLevels }))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<div className="grid gap-3 sm:grid-cols-2">
				<Field label="Name"><input className="input input-sm w-full" value={f.label} onChange={(e) => setF({ ...f, label: e.target.value })} /></Field>
				{!r && <Field label="Short name" hint="Lowercase, e.g. cashier."><input className="input input-sm w-full" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value.toLowerCase() })} /></Field>}
				<div className="sm:col-span-2"><Field label="What it’s for"><input className="input input-sm w-full" value={f.description} onChange={(e) => setF({ ...f, description: e.target.value })} /></Field></div>
			</div>
			<div className="max-h-72 overflow-y-auto rounded-box border border-base-300">
				{cat.areas.map((a) => (
					<div key={a.key} className="flex items-center justify-between gap-3 border-b border-base-300/50 px-4 py-2 last:border-0">
						<div><p className="text-sm font-medium">{a.label}</p><p className="text-xs text-base-content/60">{a.description}</p></div>
						<select className="select select-xs w-28" value={levels[a.key]} onChange={(e) => setLevels({ ...levels, [a.key]: e.target.value })} aria-label={a.label}><option value="none">No access</option><option value="read">View</option><option value="write">Change</option></select>
					</div>
				))}
			</div>
		</Modal>
	);
}
