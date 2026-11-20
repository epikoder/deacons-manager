import { useEffect, useState } from "react";
import { get, post, put } from "@/api/client";
import { useCan } from "@/api/session";
import { confirmAction } from "@/ui/confirm";
import { ago } from "@/ui/format";
import { changed, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, Field, PageHeader, TableState } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";

interface Field_ { key: string; label: string; help: string; kind: string }
interface Settings { fields: Field_[]; values: Record<string, string | number> }
interface Source { id: number; name: string; url: string; kind: string; site_url: string; since: string; active: boolean; last_pulled_at: string | null; last_error: string; last_count: number; replaced_by: string; retired_at: string | null; archived_at: string | null; orders: number }

/** What the office sets once for everything, grouped by what it affects. Each group has its own Save. */
const GROUPS: { title: string; subtitle: string; keys: string[]; after?: string }[] = [
	{ title: "Pricing and earnings", subtitle: "What a book costs the office, what the office keeps, and how far an affiliate may raise a price. Money is in whole naira.", keys: ["book_cost", "office_rate", "max_markup"], after: "Saved. Publish the stores to update their prices" },
	{ title: "Customer contact", subtitle: "What every storefront shows a customer for help and chat.", keys: ["office_phone", "whatsapp_group_link", "whatsapp_message"], after: "Saved. Publish the stores to update their pages" },
	{ title: "Connecting stores", subtitle: "Where a store’s domain points, and where the stores send their orders.", keys: ["edge_host", "edge_ip", "api_url"], after: "Saved. Publish the stores to update their pages" },
];

export default function SettingsPage() {
	useTitle("Settings");
	const write = useCan()("settings", true);
	const q = useQuery(() => get<Settings>("/api/settings"), []);
	const fields = q.data?.fields ?? [];
	const known = new Set(GROUPS.flatMap((g) => g.keys));
	const groups = [...GROUPS, { title: "Other", subtitle: "", keys: fields.filter((f) => !known.has(f.key)).map((f) => f.key) }];
	return (
		<>
			<PageHeader title="Settings">Values the office sets once for everything.</PageHeader>
			{q.loading && !q.data && <div className="skeleton h-40 w-full" />}
			{q.error && <p className="text-error">{q.error}</p>}
			{q.data && groups.map((g) => {
				const mine = fields.filter((f) => g.keys.includes(f.key));
				return mine.length ? <SettingsGroup key={g.title} title={g.title} subtitle={g.subtitle} fields={mine} values={q.data!.values} write={write} after={g.after} onSaved={q.reload} /> : null;
			})}
			<Sources write={write} />
		</>
	);
}

function SettingsGroup({ title, subtitle, fields, values, write, after, onSaved }: { title: string; subtitle: string; fields: Field_[]; values: Record<string, string | number>; write: boolean; after?: string; onSaved: () => void }) {
	const saved = Object.fromEntries(fields.map((f) => [f.key, String(values[f.key] ?? "")]));
	const [v, setV] = useState<Record<string, string>>(saved);
	const [busy, setBusy] = useState(false);
	const savedKey = JSON.stringify(saved);
	useEffect(() => setV(saved), [savedKey]); // eslint-disable-line react-hooks/exhaustive-deps
	const dirty = changed(v, saved);
	const save = async () => {
		setBusy(true);
		try { await put("/api/settings", v); toast.success(after ?? "Settings saved"); onSaved(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Card title={title} subtitle={subtitle || undefined} actions={write && dirty && <button className="btn btn-primary btn-sm" disabled={busy} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button>}>
			<div className="grid gap-4 md:grid-cols-2">
				{fields.map((f) => (
					<Field key={f.key} label={f.label} hint={f.help}>
						<input className="input input-sm w-full" type={f.kind === "number" || f.kind === "percent" ? "number" : "text"} disabled={!write} value={v[f.key] ?? ""} onChange={(e) => setV({ ...v, [f.key]: e.target.value })} />
					</Field>
				))}
			</div>
		</Card>
	);
}

function Sources({ write }: { write: boolean }) {
	const q = useQuery(() => get<Source[]>("/api/sources"), []);
	const [edit, setEdit] = useState<Source | "new">();
	const [pulling, setPulling] = useState<number>();
	const [showArchived, setShowArchived] = useState(false);
	const archived = q.data?.filter((s) => s.archived_at) ?? [];
	const shown = q.data?.filter((s) => showArchived || !s.archived_at);
	const pull = async (s: Source) => {
		setPulling(s.id);
		try { const r = await post<{ fetched: number; inserted: number }>(`/api/sources/${s.id}/pull`, {}); toast.success(`${s.name}: ${r.inserted} new of ${r.fetched} checked`); } catch (e) { fail(e); } finally { setPulling(undefined); q.reload(); }
	};
	const archive = async (s: Source) => {
		if (!(await confirmAction({ title: `Archive ${s.name}?`, message: `It leaves this list and website status, and nothing is pulled from it. Nothing is deleted: its ${s.orders} order${s.orders === 1 ? "" : "s"} stay on record under “${s.name}”, and you can bring it back from “Show archived”.`, confirmText: "Archive" }))) return;
		try { await post(`/api/sources/${s.id}/archive`, {}); toast.success(`${s.name} archived`); q.reload(); } catch (e) { fail(e); }
	};
	const restore = async (s: Source) => {
		try { await post(`/api/sources/${s.id}/restore`, {}); toast.success(`${s.name} is back in the list`); q.reload(); } catch (e) { fail(e); }
	};
	return (
		<Card title="Order sources (older websites)" subtitle="The affiliates’ older websites the server pulls orders from. Storefronts replace them: hand a site over to its storefront when it goes live. Every order already in stays on record under the source’s name and with its affiliate; only the pulling stops." actions={<>{archived.length > 0 && <label className="flex cursor-pointer items-center gap-2 text-sm"><input type="checkbox" className="toggle toggle-sm" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} />Show archived ({archived.length})</label>}{write && <button className="btn btn-sm btn-primary" onClick={() => setEdit("new")}><Icon name="plus" className="size-4" /> Add source</button>}</>} pad={false}>
			<table className="table table-sm">
				<thead><tr><th>Website</th><th>How it’s read</th><th>Status</th><th>Orders kept</th><th /></tr></thead>
				<tbody>
					{shown?.map((s) => (
						<tr key={s.id} className={s.active ? "" : "opacity-70"}>
							<td data-primary data-label="Website" className="font-medium">{s.name}<div className="max-w-64 truncate font-normal text-base-content/60">{s.url}</div></td>
							<td data-label="How it’s read">{s.kind === "jamb_waec" ? "Older page (api.php)" : "Newer page (orders_v1)"}</td>
							<td data-label="Status">
								{s.archived_at ? <span className="badge badge-sm badge-ghost">Archived</span>
									: s.replaced_by ? <span className="badge badge-sm badge-info no-shape">Replaced by <a className="ml-1 underline" href="/storefronts">{s.replaced_by}</a></span>
									: !s.active ? <span className="badge badge-sm badge-ghost">Paused</span>
									: s.last_error ? <span className="text-error">{s.last_error}</span>
									: <span>Pulled {ago(s.last_pulled_at)} · {s.last_count} new</span>}
								{s.archived_at && s.replaced_by && <span className="ml-1 text-xs text-base-content/60">replaced by {s.replaced_by}</span>}
							</td>
							<td data-label="Orders kept">{s.orders}</td>
							<td data-actions>{write && (s.archived_at
								? <button className="btn btn-xs" onClick={() => void restore(s)}>Restore</button>
								: <>{s.active && <button className="btn btn-xs" disabled={pulling === s.id} onClick={() => void pull(s)}>{pulling === s.id ? <span className="loading loading-spinner loading-xs" /> : "Pull now"}</button>}<button className="btn btn-xs" onClick={() => setEdit(s)}>{s.replaced_by ? "Edit" : "Edit or hand over"}</button><button className="btn btn-ghost btn-xs" onClick={() => void archive(s)}>Archive</button></>)}</td>
						</tr>
					))}
					<TableState loading={q.loading} error={q.error} empty={!shown?.length} cols={5} emptyText="No sources" onRetry={q.reload} />
				</tbody>
			</table>
			{edit && <SourceDialog s={edit === "new" ? undefined : edit} onClose={() => setEdit(undefined)} onDone={q.reload} />}
		</Card>
	);
}

function SourceDialog({ s, onClose, onDone }: { s?: Source; onClose: () => void; onDone: () => void }) {
	const [init] = useState({ name: s?.name ?? "", url: s?.url ?? "", kind: s?.kind ?? "product_table", site_url: s?.site_url ?? "", since: s?.since ?? "2024-12-01", active: s?.active ?? true, replaced_by: s?.replaced_by ?? "" });
	const [f, setF] = useState(init);
	const stores = useQuery(() => get<{ sites: { site: { slug: string; name: string } }[] }>("/api/storefront/sites").catch(() => ({ sites: [] })), []);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try { await (s ? put(`/api/sources/${s.id}`, f) : post("/api/sources", f)); toast.success(f.replaced_by ? "Handed over — no new orders are pulled from it" : "Source saved"); onDone(); onClose(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal title={s ? "Edit source" : "Add source"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.name || !f.url || (!!s && !changed(f, init))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<Field label="Name" hint={s ? "Stamped on every order from this site, so it can’t be changed." : "Stamped on every order from this site. Choose it once."}><input className="input input-sm w-full" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} disabled={!!s} /></Field>
			<Field label="Orders address"><input className="input input-sm w-full" value={f.url} onChange={(e) => setF({ ...f, url: e.target.value })} placeholder="https://…/api.php" /></Field>
			<Field label="How the site answers"><select className="select select-sm w-full" value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })}><option value="jamb_waec">api.php (older sites)</option><option value="product_table">/api/orders_v1 (newer sites)</option></select></Field>
			<Field label="Only orders since"><input type="date" className="input input-sm w-full" value={f.since} onChange={(e) => setF({ ...f, since: e.target.value })} /></Field>
			<Field label="Replaced by a storefront" hint="Pick the storefront that took over. The server stops pulling from this site; its orders stay on record and with its affiliate.">
				<select className="select select-sm w-full" value={f.replaced_by} onChange={(e) => setF({ ...f, replaced_by: e.target.value })}>
					<option value="">Not replaced</option>
					{stores.data?.sites.map((x) => <option key={x.site.slug} value={x.site.slug}>{x.site.name} ({x.site.slug})</option>)}
				</select>
			</Field>
			<label className="flex items-center gap-2 text-sm"><input type="checkbox" className="toggle toggle-sm toggle-primary" checked={f.active && !f.replaced_by} disabled={!!f.replaced_by} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Pull from this site</label>
		</Modal>
	);
}
