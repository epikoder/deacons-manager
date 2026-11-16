import { useState } from "react";
import { get, post, put } from "@/api/client";
import { usePageContext } from "vike-react/usePageContext";
import { useCan } from "@/api/session";
import { BooksEditor, booksText, useSubjects, type Books } from "@/ui/books";
import { confirmAction } from "@/ui/confirm";
import { ago, dateTime, naira, num } from "@/ui/format";
import { changed, useQuery, useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, Field, PageHeader, Status, TableState, Tile } from "@/ui/kit";
import { Modal } from "@/ui/modal";
import { DomainLine, HealthBadge, conversion, type SitePerf, type SourcePerf } from "@/ui/siteHealth";
import { ThemesTab } from "@/ui/themesTab";
import { fail, toast } from "@/ui/toast";

interface SiteItem {
	site: { affiliate_id: string; slug: string; name: string; status: string; theme: string | null; domains: string[]; orders: number; published_at: string | null };
	pending: boolean;
}
interface Product { id: number; code: string; name: string; item: string; exam: string; books: number; books_config: Books; price: number; sort: number; active: boolean }

export default function Storefronts() {
	useTitle("Storefronts");
	const can = useCan();
	const { urlParsed } = usePageContext();
	const [tab, setTab] = useState(urlParsed.search.tab === "performance" ? "performance" : "sites");
	const write = can("storefronts", true);
	return (
		<>
			<PageHeader title="Storefronts">Affiliate pages that are published to the bucket and loaded by a one-line stub on each affiliate’s own site. A change here reaches every site when you publish.</PageHeader>
			<div role="tablist" className="tabs tabs-box w-fit">
				{[["sites", "Stores"], ["performance", "Websites"], ["products", "Bundles and prices"], ["themes", "Themes"]].map(([k, l]) => <button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k!)}>{l}</button>)}
			</div>
			{tab === "sites" && <Sites write={write} />}
			{tab === "performance" && <Websites write={write} />}
			{tab === "products" && <Products write={write} />}
			{tab === "themes" && <Themes write={write} />}
		</>
	);
}

function Sites({ write }: { write: boolean }) {
	const q = useQuery(() => get<{ sites: SiteItem[]; storage: boolean }>("/api/storefront/sites"), []);
	const [adding, setAdding] = useState(false);
	const [busy, setBusy] = useState(false);
	const publishAll = async () => {
		if (!(await confirmAction({ title: "Publish every store?", message: "The loader, the host list and every store’s page are written to the bucket. Only stores that changed are rewritten.", confirmText: "Publish all" }))) return;
		setBusy(true);
		try { const r = await post<{ changed: number }>("/api/storefront/publish", {}); toast.success(r.changed ? `${r.changed} store${r.changed === 1 ? "" : "s"} published` : "Everything was already up to date"); q.reload(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	const pending = q.data?.sites.filter((s) => s.pending).length ?? 0;
	return (
		<>
			{q.data && !q.data.storage && <div className="alert alert-warning text-sm"><span>File storage isn’t configured on the server, so stores can’t be published yet (set the S3 variables).</span></div>}
			{write && (
				<div className="flex flex-wrap gap-2">
					<button className="btn btn-primary btn-sm" onClick={() => setAdding(true)}><Icon name="plus" className="size-4" /> Add store</button>
					<button className="btn btn-sm" disabled={busy || !pending} title={pending ? undefined : "Every store is up to date"} onClick={() => void publishAll()}>{busy && <span className="loading loading-spinner loading-xs" />}Publish all{pending ? ` (${pending} changed)` : ""}</button>
				</div>
			)}
			<div>
				<table className="table table-sm">
					<thead><tr><th>Store</th><th>Addresses</th><th>Theme</th><th>Orders</th><th>Published</th><th>Status</th></tr></thead>
					<tbody>
						{q.data?.sites.map(({ site: s, pending: p }) => (
							<tr key={s.affiliate_id} className="cursor-pointer" onClick={() => (window.location.href = `/storefronts/${s.affiliate_id}`)}>
								<td data-primary data-label="Store" className="font-medium"><a href={`/storefronts/${s.affiliate_id}`} onClick={(e) => e.stopPropagation()}>{s.name}</a><div className="font-normal text-base-content/60">{s.slug}</div></td>
								<td data-label="Addresses" className="max-w-56 truncate">{s.domains.join(", ") || "—"}</td>
								<td data-label="Theme">{s.theme ?? "Default"}</td>
								<td data-label="Orders">{s.orders}</td>
								<td data-label="Published">{s.published_at ? ago(s.published_at) : "Never"} {p && <span className="badge badge-xs badge-warning ml-1">changes waiting</span>}</td>
								<td data-label="Status"><Status value={s.status} /></td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.sites.length} cols={6} emptyText="No stores yet" hint="Add one for an affiliate to give them a page." onRetry={q.reload} />
					</tbody>
				</table>
			</div>
			{adding && <AddSite onClose={() => setAdding(false)} />}
		</>
	);
}

function AddSite({ onClose }: { onClose: () => void }) {
	const affiliates = useQuery(() => get<{ id: string; fullname: string; slug: string | null }[]>("/api/affiliates"), []);
	const [affiliate, setAffiliate] = useState("");
	const [slug, setSlug] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try { await post("/api/storefront/sites", { affiliate_id: affiliate, slug }); window.location.href = `/storefronts/${affiliate}`; } catch (e) { fail(e); setBusy(false); }
	};
	return (
		<Modal title="Add store" onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !affiliate || !slug} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Create store</button></>}>
			<Field label="Affiliate"><select className="select select-sm w-full" value={affiliate} onChange={(e) => setAffiliate(e.target.value)}><option value="">Choose…</option>{affiliates.data?.filter((a) => !a.slug).map((a) => <option key={a.id} value={a.id}>{a.fullname}</option>)}</select></Field>
			<Field label="Address name" hint="Lowercase letters, digits and dashes. Orders from this store arrive under this name."><input className="input input-sm w-full" value={slug} onChange={(e) => setSlug(e.target.value.toLowerCase())} placeholder="nanyalove" /></Field>
		</Modal>
	);
}

function Products({ write }: { write: boolean }) {
	const q = useQuery(() => get<Product[]>("/api/storefront/products"), []);
	const [edit, setEdit] = useState<Product | "new">();
	return (
		<>
			{write && <div><button className="btn btn-primary btn-sm" onClick={() => setEdit("new")}><Icon name="plus" className="size-4" /> Add bundle</button></div>}
			<div>
				<table className="table table-sm">
					<thead><tr><th>Bundle</th><th>Exam</th><th>Books</th><th>Default price</th><th>Status</th><th /></tr></thead>
					<tbody>
						{q.data?.map((p) => (
							<tr key={p.id}>
								<td data-primary data-label="Bundle" className="font-medium">{p.name}<div className="font-normal text-base-content/60">{p.code}</div></td>
								<td data-label="Exam">{p.exam || "—"}</td>
								<td data-label="Books">{p.books}{Object.keys(p.books_config).length > 0 && <div className="max-w-56 truncate text-base-content/60">{booksText(p.books_config)}</div>}</td>
								<td data-label="Default price" className="font-semibold">{naira(p.price)}</td>
								<td data-label="Status"><Status value={p.active ? "active" : "disabled"} /></td>
								<td data-actions>{write && <button className="btn btn-xs" onClick={() => setEdit(p)}>Edit</button>}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.length} cols={6} emptyText="No bundles" onRetry={q.reload} />
					</tbody>
				</table>
			</div>
			<p className="text-xs text-base-content/60">Changing a default price changes every store on the next publish; affiliates’ markups stay on top. Give a bundle a fixed book list so deliveries know what leaves the agent’s stock.</p>
			{edit && <ProductDialog p={edit === "new" ? undefined : edit} onClose={() => setEdit(undefined)} onDone={q.reload} />}
		</>
	);
}

function ProductDialog({ p, onClose, onDone }: { p?: Product; onClose: () => void; onDone: () => void }) {
	const subjects = useSubjects();
	const [init] = useState({ code: p?.code ?? "", name: p?.name ?? "", item: p?.item ?? "", exam: p?.exam ?? "jamb", books: p?.books ?? 0, price: p?.price ?? 0, sort: p?.sort ?? 0, active: p?.active ?? true, books_config: p?.books_config ?? ({} as Books) });
	const [f, setF] = useState(init);
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try { await (p ? put(`/api/storefront/products/${p.id}`, f) : post("/api/storefront/products", f)); toast.success("Bundle saved — publish to update the stores"); onDone(); onClose(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	return (
		<Modal wide title={p ? "Edit bundle" : "Add bundle"} onClose={onClose} actions={<><button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button><button className="btn btn-primary btn-sm" disabled={busy || !f.code || !f.name || (!!p && !changed(f, init))} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}Save</button></>}>
			<div className="grid gap-3 sm:grid-cols-2">
				<Field label="Name"><input className="input input-sm w-full" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></Field>
				<Field label="Code" hint="Lowercase, used in the page."><input className="input input-sm w-full" value={f.code} onChange={(e) => setF({ ...f, code: e.target.value.toLowerCase() })} /></Field>
				<Field label="Order item" hint="What the order says it is."><input className="input input-sm w-full" value={f.item} onChange={(e) => setF({ ...f, item: e.target.value })} placeholder="Jamb Science" /></Field>
				<Field label="Exam"><select className="select select-sm w-full" value={f.exam} onChange={(e) => setF({ ...f, exam: e.target.value })}><option value="jamb">JAMB</option><option value="waec">WAEC</option><option value="both">JAMB & WAEC</option></select></Field>
				<Field label="Number of books"><input type="number" className="input input-sm w-full" value={f.books} onChange={(e) => setF({ ...f, books: Number(e.target.value) })} /></Field>
				<Field label="Default price (₦)"><input type="number" className="input input-sm w-full" value={f.price} onChange={(e) => setF({ ...f, price: Number(e.target.value) })} /></Field>
				<Field label="Sort"><input type="number" className="input input-sm w-full" value={f.sort} onChange={(e) => setF({ ...f, sort: Number(e.target.value) })} /></Field>
				<label className="flex items-center gap-2 self-end text-sm"><input type="checkbox" className="toggle toggle-sm toggle-primary" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> On sale</label>
			</div>
			<Field label="Fixed book list (optional)" hint="Fill it in and every order for this bundle starts with these books."><BooksEditor subjects={subjects} value={f.books_config} onChange={(b) => setF({ ...f, books_config: b })} /></Field>
		</Modal>
	);
}

function Themes({ write }: { write: boolean }) {
	return <ThemesTab write={write} />;
}

function Websites({ write }: { write: boolean }) {
	const [days, setDays] = useState(30);
	const q = useQuery(() => get<{ sites: SitePerf[]; sources: SourcePerf[]; totals: Record<string, number> }>(`/api/storefront/performance?days=${days}`), [days]);
	const [busy, setBusy] = useState(false);
	const check = async () => {
		setBusy(true);
		try { const r = await post<{ checked: number }>("/api/storefront/check", {}); toast.success(`${r.checked} address${r.checked === 1 ? "" : "es"} checked`); q.reload(); } catch (e) { fail(e); } finally { setBusy(false); }
	};
	const t = q.data?.totals;
	const attention = t ? t.down + t.degraded + t.stub_missing + t.slow + t.sources_down : 0;
	return (
		<>
			<div className="flex flex-wrap items-center gap-2">
				<select className="select select-sm w-40" value={days} onChange={(e) => setDays(Number(e.target.value))} aria-label="Period">
					<option value={7}>Last 7 days</option>
					<option value={30}>Last 30 days</option>
					<option value={90}>Last 90 days</option>
				</select>
				{write && <button className="btn btn-sm" disabled={busy} onClick={() => void check()}>{busy && <span className="loading loading-spinner loading-xs" />}Check all websites now</button>}
				<p className="text-xs text-base-content/60">The server visits every address every 15 minutes. Page loads are counted by the storefront itself.</p>
			</div>
			<div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
				<Tile tone={3} shape="di" label="Live" value={num(t?.live)} hint={`of ${num(q.data?.sites.length)} stores`} />
				<Tile tone={attention ? 2 : 4} shape="tr" label="Need a look" value={num(attention)} hint={attention ? "down, slow or missing the storefront" : "everything answers"} />
				<Tile tone={1} shape="sq" label="Page loads" value={num(t?.views)} hint={`last ${days} days`} />
				<Tile tone={5} shape="cd" label="Orders from stores" value={num(t?.orders)} hint={t && t.views ? `${(Math.round((t.orders / t.views) * 1000) / 10)}% of page loads` : undefined} />
			</div>
			<Card title="Storefronts" subtitle="Each store’s websites, how they answer, and how the page is doing." pad={false}>
				<table className="table table-sm">
					<thead><tr><th>Store</th><th>Status</th><th>Websites</th><th>Page loads</th><th>Orders</th><th>Orders per load</th><th>Last order</th></tr></thead>
					<tbody>
						{q.data?.sites.map((s) => (
							<tr key={s.affiliate_id} className="cursor-pointer" onClick={() => (window.location.href = `/storefronts/${s.affiliate_id}`)}>
								<td data-primary data-label="Store" className="font-medium"><a href={`/storefronts/${s.affiliate_id}`} onClick={(e) => e.stopPropagation()}>{s.name}</a><div className="font-normal text-base-content/60">{s.slug}</div></td>
								<td data-label="Status"><HealthBadge health={s.health} /></td>
								<td data-label="Websites"><ul>{s.domains.map((d) => <DomainLine key={d.host} d={d} />)}{!s.domains.length && <span className="text-base-content/50">—</span>}</ul></td>
								<td data-label="Page loads">{num(s.views)}</td>
								<td data-label="Orders">{num(s.orders)}</td>
								<td data-label="Orders per load">{conversion(s.conversion)}</td>
								<td data-label="Last order">{s.last_order_at ? ago(s.last_order_at) : "never"}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.sites.length} cols={7} emptyText="No stores yet" onRetry={q.reload} />
					</tbody>
				</table>
			</Card>
			<Card title="Order sources" subtitle="The older affiliate websites the server pulls orders from." pad={false}>
				<table className="table table-sm">
					<thead><tr><th>Website</th><th>Status</th><th>Answers in</th><th>Up (30 days)</th><th>Orders</th><th>Last order</th><th>Last pulled</th></tr></thead>
					<tbody>
						{q.data?.sources.map((s) => (
							<tr key={s.id} className={s.active ? "" : "opacity-50"}>
								<td data-primary data-label="Website" className="font-medium">{s.name}<div className="max-w-56 truncate font-normal text-base-content/60">{s.site_url}</div></td>
								<td data-label="Status">{s.ok === null ? <span className="badge badge-sm badge-ghost">Not checked yet</span> : s.ok ? <span className="badge badge-sm badge-success">Up</span> : <span className="badge badge-sm badge-error" title={s.error ?? ""}>Down</span>}{s.last_error && <div className="mt-1 text-xs text-error">Orders: {s.last_error}</div>}</td>
								<td data-label="Answers in">{s.latency_ms != null && s.ok ? `${s.latency_ms} ms` : "—"}</td>
								<td data-label="Up (30 days)">{s.uptime != null ? `${s.uptime}%` : "—"}</td>
								<td data-label="Orders">{num(s.orders)}</td>
								<td data-label="Last order">{s.last_order_at ? ago(s.last_order_at) : "never"}</td>
								<td data-label="Last pulled">{s.last_pulled_at ? dateTime(s.last_pulled_at) : "never"}</td>
							</tr>
						))}
						<TableState loading={q.loading} error={q.error} empty={!q.data?.sources.length} cols={7} emptyText="No order sources" onRetry={q.reload} />
					</tbody>
				</table>
			</Card>
		</>
	);
}
