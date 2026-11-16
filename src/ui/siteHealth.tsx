import { ago, num } from "./format";

export interface DomainCheck {
	host: string;
	ok: boolean | null;
	http_status: number | null;
	latency_ms: number | null;
	embed_found: boolean | null;
	error: string | null;
	fail_streak: number;
	checked_at: string | null;
	uptime: number | null;
}

export interface SitePerf {
	affiliate_id: string;
	slug: string;
	name: string;
	status: string;
	views: number;
	orders: number;
	delivered: number;
	conversion: number | null;
	last_order_at: string | null;
	last_view_day: string | null;
	published_at: string | null;
	health: string;
	domains: DomainCheck[];
}

export interface SourcePerf {
	id: number;
	name: string;
	site_url: string;
	active: boolean;
	last_pulled_at: string | null;
	last_error: string;
	ok: boolean | null;
	http_status: number | null;
	latency_ms: number | null;
	error: string | null;
	fail_streak: number;
	checked_at: string | null;
	uptime: number | null;
	orders: number;
	last_order_at: string | null;
}

export const HEALTH: Record<string, { label: string; badge: string; help: string }> = {
	live: { label: "Live", badge: "badge-success", help: "Reachable, the storefront is on the page and it answers quickly." },
	slow: { label: "Slow", badge: "badge-warning", help: "Reachable, but the page takes more than 3 seconds to answer." },
	stub_missing: { label: "Storefront missing", badge: "badge-warning", help: "The site answers, but the page doesn’t carry the storefront snippet." },
	degraded: { label: "Partly down", badge: "badge-warning", help: "Some of its addresses answer and some don’t." },
	down: { label: "Down", badge: "badge-error", help: "None of its addresses answer." },
	unchecked: { label: "Not checked yet", badge: "badge-ghost", help: "The server hasn’t visited it yet." },
	no_address: { label: "No address", badge: "badge-ghost", help: "No website is attached to this store yet." },
	disabled: { label: "Switched off", badge: "badge-ghost", help: "The store isn’t taking orders." },
};

export function HealthBadge({ health }: { health: string }) {
	const h = HEALTH[health] ?? HEALTH.unchecked!;
	return (
		<span className={`badge badge-sm ${h.badge}`} title={h.help}>
			{h.label}
		</span>
	);
}

export function DomainLine({ d }: { d: DomainCheck }) {
	const state = d.ok === null ? "not checked" : d.ok ? `${d.latency_ms ?? "?"} ms` : d.error || "down";
	return (
		<li className="flex flex-wrap items-center justify-between gap-2 py-2 text-sm">
			<span className="flex items-center gap-2">
				<span className="sh sh-ci size-2.5" style={{ ["--c" as string]: d.ok === null ? "var(--color-base-300)" : d.ok ? "var(--color-success)" : "var(--color-error)" }} />
				<a className="link" href={`https://${d.host}`} target="_blank" rel="noreferrer">{d.host}</a>
			</span>
			<span className="text-base-content/70">
				{state}
				{d.ok && d.embed_found === false && " · storefront snippet not found"}
				{d.uptime != null && ` · ${d.uptime}% up`}
				{d.fail_streak > 1 && ` · down for ${d.fail_streak} checks`}
				{d.checked_at && ` · checked ${ago(d.checked_at)}`}
			</span>
		</li>
	);
}

/** Page loads as bars, with the orders each day marked underneath. */
export function DailyChart({ daily }: { daily: { day: string; views: number; orders: number }[] }) {
	const max = Math.max(1, ...daily.map((d) => d.views), ...daily.map((d) => d.orders));
	return (
		<div>
			<div className="flex h-32 items-end gap-[3px]">
				{daily.map((d, i) => (
					<div key={d.day} className="flex h-full min-w-0 flex-1 flex-col justify-end" title={`${d.day}: ${d.views} visits, ${d.orders} orders`}>
						<div className="grow-y w-full rounded-t-sm" style={{ height: `${(d.views / max) * 100}%`, minHeight: d.views ? 2 : 0, background: "var(--cat-1)", ["--i" as string]: i }} />
					</div>
				))}
			</div>
			<div className="mt-1 flex h-3 items-center gap-[3px]">
				{daily.map((d) => (
					<div key={d.day} className="flex flex-1 justify-center">{d.orders > 0 && <span className="sh sh-di size-2" style={{ ["--c" as string]: "var(--cat-3)" }} title={`${d.orders} orders`} />}</div>
				))}
			</div>
			<div className="mt-2 flex flex-wrap gap-4 text-xs text-base-content/60">
				<span className="flex items-center gap-1"><span className="sh sh-sq size-2.5" style={{ ["--c" as string]: "var(--cat-1)" }} />Page loads</span>
				<span className="flex items-center gap-1"><span className="sh sh-di size-2.5" style={{ ["--c" as string]: "var(--cat-3)" }} />Day with orders</span>
				<span>{num(daily.reduce((a, d) => a + d.views, 0))} loads · {num(daily.reduce((a, d) => a + d.orders, 0))} orders</span>
			</div>
		</div>
	);
}

export const conversion = (c: number | null) => (c === null ? "—" : `${c}%`);
