import { useEffect, useMemo, useRef, useState } from "react";
import { del, get, post, put, putFile } from "@/api/client";
import { confirmAction } from "./confirm";
import { changed, useDebounced, useQuery } from "./hooks";
import { Icon } from "./icons";
import { InsertMenu } from "./insertMenu";
import { Card, Field } from "./kit";
import { Modal } from "./modal";
import { FILE_MAX, FILE_TYPES, FILES_COUNT, FILES_TOTAL, cleanPath, inlineFiles, readThemeFile, type ImportedTheme, type ThemeFile } from "./themeImport";
import { ThemeFrame, sampleSite, type SiteSnapshot, type Theme } from "./themeFrame";
import { fail, toast } from "./toast";

const TOKENS: [string, string][] = [["primary", "Main colour"], ["primaryText", "Text on main"], ["accent", "Accent"], ["background", "Page"], ["surface", "Cards"], ["text", "Text"], ["muted", "Quiet text"]];
const BLANK_HTML = `<header>
	<h1>{{name}}</h1>
	{{#if phone}}<a href="{{call_link}}">Call {{phone}}</a>{{/if}}
</header>

<section>
	<h2>Choose your bundle</h2>
	{{#each products}}
	<button type="button" data-p50-choose="{{code}}">{{name}} · {{price_text}}</button>
	{{/each}}
</section>

<section id="order">
	{{order_form}}
</section>
`;

/** The designs a store can wear: a gallery drawn with sample data, and an editor with a live preview. */
export function ThemesTab({ write }: { write: boolean }) {
	const q = useQuery(() => get<Theme[]>("/api/storefront/themes"), []);
	const [edit, setEdit] = useState<Theme | "new" | { imported: ImportedTheme }>();
	const pick = useRef<HTMLInputElement>(null);
	const importFile = async (f?: File) => {
		if (!f) return;
		try {
			const imported = await readThemeFile(f);
			setEdit({ imported });
		} catch (e) { fail(e); }
		if (pick.current) pick.current.value = "";
	};
	const makeDefault = async (t: Theme) => {
		if (!(await confirmAction({ title: `Make “${t.name}” the default theme?`, message: "Stores that haven’t chosen a theme use it.", confirmText: "Make default" }))) return;
		try { await post(`/api/storefront/themes/${t.id}/default`, {}); toast.success("Default theme changed"); q.reload(); } catch (e) { fail(e); }
	};
	const copy = async (t: Theme) => {
		try { const c = await post<Theme>(`/api/storefront/themes/${t.id}/duplicate`, {}); toast.success("Copy made — edit it to make it your own"); q.reload(); setEdit(c); } catch (e) { fail(e); }
	};
	const remove = async (t: Theme) => {
		if (!(await confirmAction({ title: `Delete “${t.name}”?`, message: t.sites ? `${t.sites} store${t.sites === 1 ? "" : "s"} use it and will fall back to the default theme.` : "No store uses it.", confirmText: "Delete theme", destructive: true }))) return;
		try { await del(`/api/storefront/themes/${t.id}`); toast.success("Theme deleted"); q.reload(); } catch (e) { fail(e); }
	};
	return (
		<>
			<div className="flex flex-wrap items-center gap-3">
				{write && <button className="btn btn-primary btn-sm" onClick={() => setEdit("new")}><Icon name="plus" className="size-4" /> New theme</button>}
				{write && <button className="btn btn-sm" onClick={() => pick.current?.click()}>Import theme</button>}
				<input ref={pick} type="file" accept=".zip,.html,.htm" className="hidden" aria-label="Import a theme" onChange={(e) => void importFile(e.target.files?.[0])} />
				<p className="text-sm text-base-content/60">A theme is a complete page design: its layout, its styling and where the store’s phone, links and prices go.</p>
			</div>
			<div className="grid gap-5 md:grid-cols-2 xl:grid-cols-3">
				{q.data?.map((t) => (
					<Card key={t.id} title={t.name} subtitle={t.key} actions={<span className="flex gap-1">{t.is_default && <span className="badge badge-sm badge-info no-shape">Default</span>}{t.builtin && <span className="badge badge-sm badge-ghost no-shape">Built in</span>}</span>}>
						<ThemeFrame theme={t} thumb height={260} />
						<p className="mt-3 line-clamp-3 text-sm text-base-content/70">{t.description || "No description."}</p>
						<p className="mt-1 text-xs text-base-content/60">{t.sites} store{t.sites === 1 ? "" : "s"}</p>
						{write && (
							<div className="mt-4 flex flex-wrap gap-2">
								<button className="btn btn-xs" onClick={() => setEdit(t)}>Edit</button>
								<button className="btn btn-xs" onClick={() => void copy(t)}>Duplicate</button>
								{!t.is_default && <button className="btn btn-xs" onClick={() => void makeDefault(t)}>Make default</button>}
								{!t.is_default && <button className="btn btn-ghost btn-xs text-error" onClick={() => void remove(t)}>Delete</button>}
							</div>
						)}
					</Card>
				))}
			</div>
			{q.error && <p className="text-error">{q.error}</p>}
			{edit && <ThemeEditor key={typeof edit === "object" && "imported" in edit ? "import" : edit === "new" ? "new" : edit.id} t={edit === "new" || "imported" in edit ? undefined : edit} imported={typeof edit === "object" && "imported" in edit ? edit.imported : undefined} onClose={() => setEdit(undefined)} onDone={q.reload} />}
		</>
	);
}

interface Reference { variables: { name: string; help: string; example: string }[]; item: { name: string; help: string }[] }
interface Stored { path: string; size: number; content_type: string }
interface AssetList { base_url: string; files: Stored[] }

const kb = (n: number) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
const DEFAULT_TOKENS = { primary: "#cc6600", primaryText: "#ffffff", accent: "#fff4e8", background: "#faf9f6", surface: "#ffffff", text: "#171719", muted: "#5c5f66", radius: "14px" };

/** Where a file added from the computer goes inside the theme: pictures, fonts and documents each get a folder. */
function folderFor(name: string, type: string): string {
	return cleanPath(`${type.startsWith("image/") ? "img" : type.startsWith("font/") ? "fonts" : "docs"}/${name}`);
}

function ThemeEditor({ t, imported, onClose, onDone }: { t?: Theme; imported?: ImportedTheme; onClose: () => void; onDone: () => void }) {
	const [name, setName] = useState(t?.name ?? imported?.name ?? "");
	const [key, setKey] = useState(t?.key ?? imported?.key ?? "");
	const [description, setDescription] = useState(t?.description ?? imported?.description ?? "");
	const [font, setFont] = useState(t?.font_url ?? imported?.font_url ?? "");
	const [html, setHtml] = useState(t?.html ?? imported?.html ?? BLANK_HTML);
	const [css, setCss] = useState(t?.css ?? imported?.css ?? "");
	const [thanksHtml, setThanksHtml] = useState(t?.thanks_html ?? imported?.thanks_html ?? "");
	const [thanksCss, setThanksCss] = useState(t?.thanks_css ?? imported?.thanks_css ?? "");
	const [tokens, setTokens] = useState<Record<string, string>>(t?.tokens ?? { ...DEFAULT_TOKENS, ...(imported?.tokens ?? {}) });
	const [tab, setTab] = useState<"edit" | "preview">("edit");
	const [part, setPart] = useState<"page" | "thanks">("page");
	const [busy, setBusy] = useState("");
	const [error, setError] = useState("");
	const [storeId, setStoreId] = useState("");
	const [store, setStore] = useState<SiteSnapshot>();
	const [id, setId] = useState(t?.id);
	// Files: those already saved with the theme, those waiting to be saved (an import, or just added) and saved ones to remove.
	const [pending, setPending] = useState<ThemeFile[]>(imported?.files ?? []);
	const [removed, setRemoved] = useState<string[]>([]);
	const [notes, setNotes] = useState<string[]>(imported?.notes ?? []);
	const [menu, setMenu] = useState<{ x: number; y: number; up: boolean; height: number; mode: "html" | "css"; at: number } | null>(null);
	const htmlArea = useRef<HTMLTextAreaElement>(null);
	const cssArea = useRef<HTMLTextAreaElement>(null);
	const adder = useRef<HTMLInputElement>(null);
	const ref = useQuery(() => get<Reference>("/api/storefront/theme-reference"), []);
	const sites = useQuery(() => get<{ sites: { site: { affiliate_id: string; name: string } }[] }>("/api/storefront/sites").catch(() => ({ sites: [] })), []);
	const stored = useQuery(() => (id ? get<AssetList>(`/api/storefront/themes/${id}/assets`) : Promise.resolve<AssetList>({ base_url: "", files: [] })), [id]);
	const [init] = useState({ name: t?.name ?? "", key: t?.key ?? "", description: t?.description ?? "", font, html, css, thanksHtml, thanksCss, tokens });
	const dirty = !t || changed({ name, key, description, font, html, css, thanksHtml, thanksCss, tokens }, init) || pending.length > 0 || removed.length > 0;
	const keptFiles = (stored.data?.files ?? []).filter((f) => !removed.includes(f.path) && !pending.some((p) => p.path === f.path));
	const allFiles = [...keptFiles.map((f) => ({ path: f.path, type: f.content_type })), ...pending.map((f) => ({ path: f.path, type: f.type }))];

	// What the preview draws: pending files are shown from the computer (data: addresses) until they are saved.
	const draft = useDebounced({ html, css, font_url: font, tokens, key: key || "preview", name, thanks_html: thanksHtml, thanks_css: thanksCss }, 700);
	const previewTheme = useMemo(() => ({ ...draft, html: inlineFiles(draft.html, pending), css: inlineFiles(draft.css, pending), thanks_html: inlineFiles(draft.thanks_html, pending), thanks_css: inlineFiles(draft.thanks_css, pending) }), [draft, pending]);
	const base = stored.data?.base_url ?? "";
	const previewSite = useMemo(() => {
		const s = store ?? sampleSite(previewTheme);
		return { ...s, vars: { ...s.vars, theme_url: base } } as SiteSnapshot;
	}, [store, previewTheme, base]);

	useEffect(() => {
		if (!storeId) { setStore(undefined); return; }
		get<SiteSnapshot>(`/api/storefront/sites/${storeId}/preview`).then(setStore).catch(() => setStore(undefined));
	}, [storeId]);

	const openMenu = (mode: "html" | "css") => (e: React.MouseEvent<HTMLTextAreaElement>) => {
		const el = e.currentTarget;
		const wrap = el.parentElement!.getBoundingClientRect();
		const [x, y] = [e.clientX - wrap.left, e.clientY - wrap.top];
		// The browser selects the double-clicked word a moment after the event; the new text goes after it.
		setTimeout(() => setMenu({ x: Math.min(x, Math.max(0, wrap.width - 330)), y, up: e.clientY > window.innerHeight - 420, height: wrap.height, mode, at: el.selectionEnd }), 0);
	};
	const insert = (text: string) => {
		if (!menu) return;
		const [el, cur, set] = menu.mode === "html" ? (part === "page" ? [htmlArea.current, html, setHtml] as const : [htmlArea.current, thanksHtml, setThanksHtml] as const) : (part === "page" ? [cssArea.current, css, setCss] as const : [cssArea.current, thanksCss, setThanksCss] as const);
		const at = Math.min(menu.at, cur.length);
		set(cur.slice(0, at) + text + cur.slice(at));
		setMenu(null);
		requestAnimationFrame(() => { if (el) { el.focus(); el.selectionStart = el.selectionEnd = at + text.length; } });
	};

	const addFiles = async (list: FileList | null) => {
		if (!list) return;
		const next = [...pending];
		const msgs: string[] = [];
		let total = next.reduce((n, f) => n + f.bytes.length, 0) + keptFiles.reduce((n, f) => n + f.size, 0);
		let count = next.length + keptFiles.length;
		for (const f of Array.from(list)) {
			const ext = f.name.includes(".") ? f.name.slice(f.name.lastIndexOf(".") + 1).toLowerCase() : "";
			const type = FILE_TYPES[ext];
			if (!type) { msgs.push(`${f.name}: not a picture, font or PDF.`); continue; }
			if (f.size > FILE_MAX) { msgs.push(`${f.name}: files can be 2 MB at most.`); continue; }
			if (count >= FILES_COUNT || total + f.size > FILES_TOTAL) { msgs.push(`${f.name}: a theme can hold 60 files and 12 MB in all.`); continue; }
			const path = folderFor(f.name, type);
			const at = next.findIndex((p) => p.path === path);
			const file: ThemeFile = { path, type, bytes: new Uint8Array(await f.arrayBuffer()) };
			if (at >= 0) next[at] = file; else { next.push(file); count++; }
			total += f.size;
		}
		setPending(next);
		if (msgs.length) toast.error(msgs.join(" "));
		if (adder.current) adder.current.value = "";
	};
	const removeFile = (path: string) => {
		if (pending.some((f) => f.path === path)) setPending(pending.filter((f) => f.path !== path));
		if ((stored.data?.files ?? []).some((f) => f.path === path)) setRemoved([...removed, path]);
	};

	const save = async () => {
		setBusy("Saving…");
		setError("");
		let theme = id;
		try {
			const body = { key, name, description, tokens, html, css, font_url: font, thanks_html: thanksHtml, thanks_css: thanksCss };
			const saved = await (theme ? put<{ id: number }>(`/api/storefront/themes/${theme}`, body) : post<{ id: number }>("/api/storefront/themes", body));
			theme = saved.id;
			setId(theme);
		} catch (e) {
			setError(e instanceof Error ? e.message : "Couldn’t save");
			setBusy("");
			return;
		}
		// The theme is saved; now its files. A failure leaves the rest waiting so Save can be pressed again.
		try {
			for (const path of removed) {
				await del(`/api/storefront/themes/${theme}/assets?path=${encodeURIComponent(path)}`);
				setRemoved((r) => r.filter((x) => x !== path));
			}
			let n = 0;
			for (const f of pending) {
				setBusy(`Uploading files ${++n} of ${pending.length}…`);
				await putFile(`/api/storefront/themes/${theme}/assets?path=${encodeURIComponent(f.path)}`, f.bytes, f.type);
				setPending((p) => p.filter((x) => x.path !== f.path));
			}
		} catch (e) {
			setError(`The theme was saved, but a file wasn’t: ${e instanceof Error ? e.message : "upload failed"} Press Save to try the rest again.`);
			setBusy("");
			onDone();
			stored.reload();
			return;
		}
		toast.success("Theme saved — publish the stores to update their pages");
		onDone();
		onClose();
	};

	const html0 = part === "page" ? html : thanksHtml;
	const css0 = part === "page" ? css : thanksCss;
	return (
		<Modal
			huge
			title={t || id ? `Edit “${name || key}”` : imported ? "Import theme" : "New theme"}
			onClose={onClose}
			actions={
				<>
					{error && <p role="alert" className="mr-auto max-w-xl text-sm text-error">{error}</p>}
					<button className="btn btn-ghost btn-sm" onClick={onClose}>Cancel</button>
					<button className="btn btn-primary btn-sm" disabled={!!busy || !name || !key || !dirty} onClick={() => void save()}>{busy && <span className="loading loading-spinner loading-xs" />}{busy || (imported && !id ? "Save imported theme" : "Save theme")}</button>
				</>
			}
		>
			<div role="tablist" className="tabs tabs-border">
				<button role="tab" type="button" className={`tab ${tab === "edit" ? "tab-active" : ""}`} onClick={() => setTab("edit")}>Edit</button>
				<button role="tab" type="button" className={`tab ${tab === "preview" ? "tab-active" : ""}`} onClick={() => setTab("preview")}>Preview</button>
			</div>

			{tab === "edit" && (
				<div className="flex min-w-0 flex-col gap-4">
					{imported && !id && (
						<div role="status" className="alert alert-info alert-soft text-sm">
							<div>
								<p className="font-semibold">Imported from {imported.files.length ? `a theme with ${imported.files.length} file${imported.files.length === 1 ? "" : "s"}` : "a page"}. Nothing is saved until you press “Save imported theme”.</p>
								{notes.length > 0 && <ul className="mt-1 list-disc pl-5">{notes.map((n) => <li key={n}>{n}</li>)}</ul>}
							</div>
							<button className="btn btn-ghost btn-xs" onClick={() => setNotes([])} aria-label="Hide notes">Hide</button>
						</div>
					)}
					<div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
						<Field label="Name"><input className="input input-sm w-full" value={name} onChange={(e) => setName(e.target.value)} /></Field>
						<Field label="Key" hint="Lowercase, used internally."><input className="input input-sm w-full" value={key} onChange={(e) => setKey(e.target.value.toLowerCase())} disabled={!!t?.builtin} /></Field>
						<div className="sm:col-span-2"><Field label="What it looks like"><input className="input input-sm w-full" value={description} onChange={(e) => setDescription(e.target.value)} /></Field></div>
						<div className="sm:col-span-2 xl:col-span-4"><Field label="Font link (optional)" hint="A https://fonts.googleapis.com/ address; the CSS can then use that font."><input className="input input-sm w-full font-mono" value={font} onChange={(e) => setFont(e.target.value)} placeholder="https://fonts.googleapis.com/css2?family=Roboto:wght@400;700" /></Field></div>
					</div>

					<div role="tablist" className="tabs tabs-box w-fit">
						<button role="tab" type="button" className={`tab ${part === "page" ? "tab-active" : ""}`} onClick={() => { setMenu(null); setPart("page"); }}>Store page</button>
						<button role="tab" type="button" className={`tab ${part === "thanks" ? "tab-active" : ""}`} onClick={() => { setMenu(null); setPart("thanks"); }}>Thank-you page{thanksHtml.trim() ? "" : " (none)"}</button>
					</div>
					<p className="text-xs text-base-content/60">
						Double-click in the template to insert a placeholder, a common block or one of this theme’s files.
						{part === "thanks" ? " The thank-you page replaces the store once an order has gone through; leave it empty to show a short message in the order form instead. Link back to the store with data-p50-back on a link. It has its own styles." : " Put {{order_form}} where the order form should go. No scripts, frames or forms."}
					</p>
					<div className="grid gap-4 xl:grid-cols-2">
						<Field label={part === "page" ? "Template (HTML)" : "Thank-you template (HTML)"}>
							<div className="relative">
								<textarea key={`h-${part}`} ref={htmlArea} className="textarea textarea-sm h-[28rem] w-full font-mono text-xs leading-5" spellCheck={false} value={html0} onChange={(e) => (part === "page" ? setHtml : setThanksHtml)(e.target.value)} onDoubleClick={openMenu("html")} />
								{menu?.mode === "html" && <InsertMenu x={menu.x} y={menu.y} up={menu.up} height={menu.height} mode="html" part={part} vars={ref.data?.variables ?? []} items={ref.data?.item ?? []} files={allFiles} onPick={insert} onClose={() => setMenu(null)} />}
							</div>
						</Field>
						<Field label={part === "page" ? "Styles (CSS)" : "Thank-you styles (CSS)"} hint="Applies only to this page, never to the affiliate’s own site. The colours below are available as var(--p50-primary), var(--p50-accent)…">
							<div className="relative">
								<textarea key={`c-${part}`} ref={cssArea} className="textarea textarea-sm h-[28rem] w-full font-mono text-xs leading-5" spellCheck={false} value={css0} onChange={(e) => (part === "page" ? setCss : setThanksCss)(e.target.value)} onDoubleClick={openMenu("css")} />
								{menu?.mode === "css" && <InsertMenu x={menu.x} y={menu.y} up={menu.up} height={menu.height} mode="css" part={part} vars={[]} items={[]} files={allFiles} onPick={insert} onClose={() => setMenu(null)} />}
							</div>
						</Field>
					</div>

					<div className="rounded-box border border-base-300 p-3">
						<div className="flex flex-wrap items-center gap-3">
							<h4 className="text-sm font-semibold">Files</h4>
							<span className="text-xs text-base-content/60">Pictures, fonts and PDFs this theme uses. Refer to them as <code>{"{{theme_url}}img/hero.jpg"}</code>.</span>
							<button type="button" className="btn btn-xs ml-auto" onClick={() => adder.current?.click()}>Add files</button>
							<input ref={adder} type="file" multiple accept={Object.keys(FILE_TYPES).map((e) => `.${e}`).join(",")} className="hidden" aria-label="Add files" onChange={(e) => void addFiles(e.target.files)} />
						</div>
						{allFiles.length === 0 && <p className="mt-2 text-xs text-base-content/60">No files yet.</p>}
						<ul className="mt-3 grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
							{allFiles.map((f) => {
								const isNew = pending.some((p) => p.path === f.path);
								const size = isNew ? pending.find((p) => p.path === f.path)!.bytes.length : stored.data?.files.find((s) => s.path === f.path)?.size ?? 0;
								const src = f.type.startsWith("image/") ? (isNew ? inlineFiles(`{{theme_url}}${f.path}`, pending) : `${base}${f.path}`) : "";
								return (
									<li key={f.path} className="flex items-center gap-3 rounded-box border border-base-300 p-2 text-xs">
										{src ? <img src={src} alt="" className="size-10 shrink-0 rounded object-cover" /> : <span className="grid size-10 shrink-0 place-items-center rounded bg-base-200 font-mono uppercase">{f.path.split(".").pop()}</span>}
										<span className="min-w-0 flex-1"><span className="block truncate font-mono">{f.path}</span><span className="text-base-content/60">{kb(size)}{isNew ? " · not saved yet" : ""}</span></span>
										<button type="button" className="btn btn-ghost btn-xs text-error" onClick={() => removeFile(f.path)}>Remove</button>
									</li>
								);
							})}
						</ul>
					</div>

					<details className="rounded-box border border-base-300 p-3">
						<summary className="cursor-pointer text-sm font-semibold">Colours</summary>
						<div className="mt-3 grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
							{TOKENS.map(([k, l]) => (
								<Field key={k} label={l}><div className="flex items-center gap-2"><input type="color" className="h-8 w-10 rounded" value={tokens[k]} onChange={(e) => setTokens({ ...tokens, [k]: e.target.value })} /><input className="input input-sm w-full font-mono" value={tokens[k]} onChange={(e) => setTokens({ ...tokens, [k]: e.target.value })} /></div></Field>
							))}
							<Field label="Corner size"><input className="input input-sm w-full" value={tokens.radius} onChange={(e) => setTokens({ ...tokens, radius: e.target.value })} placeholder="14px" /></Field>
						</div>
					</details>

					<details className="rounded-box border border-base-300 p-3">
						<summary className="cursor-pointer text-sm font-semibold">All placeholders</summary>
						<p className="mt-2 text-xs text-base-content/60">
							<code>{"{{name}}"}</code> prints a value. <code>{"{{#if phone}}…{{else}}…{{/if}}"}</code> shows something only when there is a value. <code>{"{{#each products}}…{{/each}}"}</code> repeats for each bundle. <code>{'data-p50-choose="{{code}}"'}</code> on a link picks a bundle. Double-click in the template to insert one.
						</p>
						<dl className="mt-3 grid gap-x-6 gap-y-1 text-xs sm:grid-cols-2">
							{ref.data?.variables.map((v) => (<div key={v.name} className="contents"><dt className="font-mono font-semibold">{`{{${v.name}}}`}</dt><dd className="text-base-content/60">{v.help}</dd></div>))}
						</dl>
					</details>
				</div>
			)}

			{tab === "preview" && (
				<div className="flex min-w-0 flex-col gap-3">
					<div className="flex flex-wrap items-center gap-3">
						<span className="text-sm font-semibold">Preview with</span>
						<select className="select select-sm w-56" value={storeId} onChange={(e) => setStoreId(e.target.value)} aria-label="Preview with">
							<option value="">Sample store</option>
							{sites.data?.sites.map((s) => <option key={s.site.affiliate_id} value={s.site.affiliate_id}>{s.site.name}</option>)}
						</select>
						<div role="tablist" className="tabs tabs-box">
							<button role="tab" type="button" className={`tab ${part === "page" ? "tab-active" : ""}`} onClick={() => setPart("page")}>Store page</button>
							<button role="tab" type="button" className={`tab ${part === "thanks" ? "tab-active" : ""}`} onClick={() => setPart("thanks")}>Thank-you page{thanksHtml.trim() ? "" : " (none)"}</button>
						</div>
						<span className="text-xs text-base-content/60">The order form doesn’t send orders here.</span>
					</div>
					{part === "thanks" && !thanksHtml.trim() && <p className="text-sm text-base-content/60">This theme has no thank-you page, so customers see a short message in the order form. Add one on the Edit tab.</p>}
					<ThemeFrame site={previewSite} theme={previewTheme} height={Math.round(typeof window === "undefined" ? 640 : window.innerHeight * 0.58)} view={part} />
				</div>
			)}
		</Modal>
	);
}
