import type { ReactNode } from "react";
import { STATUS, naira, num } from "./format";

export function PageHeader({ title, children, actions }: { title: string; children?: ReactNode; actions?: ReactNode }) {
	return (
		<div className="flex flex-wrap items-end justify-between gap-3">
			<div>
				<h1 className="disp text-3xl leading-none sm:text-4xl">{title}</h1>
				{children && <p className="mt-2 max-w-2xl text-sm text-base-content/60">{children}</p>}
			</div>
			{actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
		</div>
	);
}

export function Card({ title, subtitle, actions, children, pad = true }: { title?: string; subtitle?: string; actions?: ReactNode; children: ReactNode; pad?: boolean }) {
	return (
		<section className="card-box overflow-hidden">
			{(title || actions) && (
				<header className="flex flex-wrap items-start justify-between gap-2 px-6 pb-3 pt-6">
					<div>
						{title && <h2 className="disp text-xl">{title}</h2>}
						{subtitle && <p className="text-sm text-base-content/60">{subtitle}</p>}
					</div>
					{actions && <div className="flex flex-wrap gap-2">{actions}</div>}
				</header>
			)}
			<div className={pad ? "px-6 pb-6" : ""}>{children}</div>
		</section>
	);
}

/** A number that matters. `tone` picks one of the five category colours (with its shape). */
export function Tile({ label, value, hint, tone = 1, shape = "sq", i = 0 }: { label: string; value: ReactNode; hint?: ReactNode; tone?: 1 | 2 | 3 | 4 | 5; shape?: "sq" | "ci" | "cd" | "di" | "tr"; i?: number }) {
	// The tile is a size container, so a long amount shrinks to fit its own width instead of running out of it.
	const chars = typeof value === "string" || typeof value === "number" ? String(value).length : 0;
	const fit = chars > 4 ? { fontSize: `min(3rem, calc(100cqw / ${(chars * 0.62).toFixed(2)}))` } : undefined;
	return (
		<div className={`tone-${tone} lift arrive rounded-[1.75rem] p-6 [container-type:inline-size]`} style={{ ["--i" as string]: i }}>
			<div className="flex items-center gap-2 text-sm font-semibold opacity-90">
				<span className={`sh sh-${shape}`} />
				{label}
			</div>
			<div className="disp mt-3 text-5xl leading-[0.95] whitespace-nowrap" style={fit}>{value}</div>
			{hint && <div className="mt-2 text-sm opacity-80">{hint}</div>}
		</div>
	);
}

export function Status({ value }: { value: string | null | undefined }) {
	const s = STATUS[value ?? "pending"] ?? { label: value ?? "—", badge: "badge-ghost" };
	return <span className={`badge badge-sm ${s.badge}`}>{s.label}</span>;
}

export function Skeleton({ rows = 5, cols = 4 }: { rows?: number; cols?: number }) {
	return (
		<>
			{Array.from({ length: rows }).map((_, r) => (
				<tr key={r}>
					{Array.from({ length: cols }).map((__, c) => (
						<td key={c}>
							<div className="skeleton h-4 w-full max-w-[10rem]" />
						</td>
					))}
				</tr>
			))}
		</>
	);
}

/** Loading, error (with Retry) or empty rows, for the body of a table. Never a blank table. */
export function TableState({ loading, error, empty, cols, emptyText, hint, onRetry }: { loading?: boolean; error?: string; empty: boolean; cols: number; emptyText: string; hint?: string; onRetry?: () => void }) {
	if (loading && empty) return <Skeleton cols={cols} />;
	if (error && empty)
		return (
			<tr>
				<td colSpan={cols} data-full className="py-10 text-center">
					<p className="text-error">{error}</p>
					{onRetry && (
						<button className="btn btn-sm mt-3" onClick={onRetry}>
							Retry
						</button>
					)}
				</td>
			</tr>
		);
	if (empty)
		return (
			<tr>
				<td colSpan={cols} data-full className="py-10 text-center">
					<p className="font-medium">{emptyText}</p>
					{hint && <p className="mt-1 text-base-content/60">{hint}</p>}
				</td>
			</tr>
		);
	return null;
}

export function Pager({ page, perPage, total, onPage }: { page: number; perPage: number; total: number; onPage: (p: number) => void }) {
	const pages = Math.max(1, Math.ceil(total / perPage));
	if (total <= perPage) return total ? <p className="px-1 text-xs text-base-content/60">{num(total)} total</p> : null;
	return (
		<div className="flex items-center justify-between gap-3 px-1 text-xs text-base-content/60">
			<span>
				Page {page} of {pages} · {num(total)} total
			</span>
			<div className="join">
				<button className="btn btn-sm join-item" disabled={page <= 1} onClick={() => onPage(page - 1)}>
					Previous
				</button>
				<button className="btn btn-sm join-item" disabled={page >= pages} onClick={() => onPage(page + 1)}>
					Next
				</button>
			</div>
		</div>
	);
}

export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
	return (
		<label className="block text-xs font-medium">
			{label}
			<div className="mt-1 font-normal">{children}</div>
			{hint && <span className="mt-1 block font-normal text-base-content/60">{hint}</span>}
		</label>
	);
}

export function Busy({ busy, children }: { busy: boolean; children: ReactNode }) {
	return (
		<>
			{busy && <span className="loading loading-spinner loading-xs" />}
			{children}
		</>
	);
}

/** Horizontal bars with a shape and the value beside each, no colour-only meaning. */
export function Bars({ rows, tone = 1, format = num }: { rows: { label: string; value: number; hint?: string }[]; tone?: number; format?: (n: number) => string }) {
	const max = Math.max(1, ...rows.map((r) => r.value));
	if (!rows.length) return <p className="py-6 text-center text-sm text-base-content/60">Nothing to show yet</p>;
	return (
		<ul className="flex flex-col gap-3">
			{rows.map((r) => (
				<li key={r.label}>
					<div className="mb-1 flex justify-between gap-3 text-sm">
						<span className="truncate font-medium">{r.label}</span>
						<span className="tabular-nums text-base-content/70">
							{format(r.value)}
							{r.hint ? ` · ${r.hint}` : ""}
						</span>
					</div>
					<div className="h-2 rounded-full bg-base-200">
						<div className="grow-x h-2 rounded-full" style={{ width: `${(r.value / max) * 100}%`, background: `var(--cat-${tone})` }} />
					</div>
				</li>
			))}
		</ul>
	);
}

/** Columns for a month series: orders as a bar, delivered as its inner fill. */
export function MonthChart({ months }: { months: { month: string; orders: number; delivered: number }[] }) {
	const max = Math.max(1, ...months.map((m) => m.orders));
	return (
		<div className="flex h-44 items-end gap-2">
			{months.map((m, i) => (
				<div key={m.month} className="flex min-w-0 flex-1 flex-col items-center gap-1" title={`${m.month}: ${m.orders} orders, ${m.delivered} delivered`}>
					<div className="flex h-36 w-full items-end overflow-hidden rounded-t-lg bg-base-200">
						<div className="grow-y relative w-full" style={{ height: `${(m.orders / max) * 100}%`, background: "var(--cat-1)", ["--i" as string]: i }}>
							<div className="absolute bottom-0 w-full" style={{ height: `${m.orders ? (m.delivered / m.orders) * 100 : 0}%`, background: "var(--cat-3)" }} />
						</div>
					</div>
					<span className="text-[10px] text-base-content/60">{m.month.slice(5)}</span>
				</div>
			))}
		</div>
	);
}

/** Money by month: what was due (delivered, less delivery pay) beside what was turned in. Two bars per month, told apart by fill and a legend. */
export function MoneyChart({ months }: { months: { month: string; due: number; paid: number }[] }) {
	const max = Math.max(1, ...months.map((m) => Math.max(m.due, m.paid)));
	return (
		<div>
			<div className="flex h-44 items-end gap-2">
				{months.map((m, i) => (
					<div key={m.month} className="flex min-w-0 flex-1 flex-col items-center gap-1" title={`${m.month}: due ${naira(m.due)}, turned in ${naira(m.paid)}`}>
						<div className="flex h-36 w-full items-end justify-center gap-0.5 rounded-t-lg bg-base-200 px-0.5">
							<div className="grow-y w-1/2 rounded-t-sm" style={{ height: `${(m.due / max) * 100}%`, background: "var(--cat-1)", ["--i" as string]: i }} />
							<div className="grow-y w-1/2 rounded-t-sm" style={{ height: `${(m.paid / max) * 100}%`, background: "var(--cat-3)", ["--i" as string]: i }} />
						</div>
						<span className="text-[10px] text-base-content/60">{m.month.slice(5)}</span>
					</div>
				))}
			</div>
			<div className="mt-3 flex flex-wrap gap-4 text-xs text-base-content/70">
				<span className="flex items-center gap-1.5"><span className="sh sh-sq" style={{ ["--c" as string]: "var(--cat-1)" }} />Due from delivered orders</span>
				<span className="flex items-center gap-1.5"><span className="sh sh-di" style={{ ["--c" as string]: "var(--cat-3)" }} />Turned in</span>
			</div>
		</div>
	);
}

/** A bar per day, for a short run of days. */
export function DayChart({ days, tone = 3 }: { days: { day: string; value: number }[]; tone?: number }) {
	const max = Math.max(1, ...days.map((d) => d.value));
	return (
		<div className="flex h-32 items-end gap-1">
			{days.map((d, i) => (
				<div key={d.day} className="flex h-full min-w-0 flex-1 items-end rounded-t-sm bg-base-200" title={`${d.day}: ${naira(d.value)}`}>
					<div className="grow-y w-full rounded-t-sm" style={{ height: `${(d.value / max) * 100}%`, background: `var(--cat-${tone})`, ["--i" as string]: i % 10 }} />
				</div>
			))}
		</div>
	);
}
