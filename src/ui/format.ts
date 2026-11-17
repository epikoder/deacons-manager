// Times arrive from the server as exact moments (UTC), and every screen shows them in the viewer's own time zone.

export const naira = (n: number | null | undefined) => (n === null || n === undefined ? "—" : "₦" + new Intl.NumberFormat("en-NG").format(n));
export const num = (n: number | null | undefined) => (n === null || n === undefined ? "—" : new Intl.NumberFormat("en-NG").format(n));

function toDate(v: string | Date | null | undefined): Date | null {
	if (!v) return null;
	if (v instanceof Date) return v;
	const d = new Date(v);
	return isNaN(d.getTime()) ? null : d;
}

export function date(v: string | Date | null | undefined) {
	const d = toDate(v);
	return d ? d.toLocaleDateString("en-NG", { day: "numeric", month: "short", year: "numeric" }) : "—";
}

export function dateTime(v: string | Date | null | undefined) {
	const d = toDate(v);
	return d ? d.toLocaleString("en-NG", { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }) : "—";
}

export function ago(v: string | Date | null | undefined) {
	const d = toDate(v);
	if (!d) return "never";
	const s = Math.round((Date.now() - d.getTime()) / 1000);
	if (s < 60) return "just now";
	if (s < 3600) return `${Math.floor(s / 60)} min ago`;
	if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
	if (s < 86400 * 30) return `${Math.floor(s / 86400)} d ago`;
	return date(d);
}

/** The time of day where the viewer is, for the greeting. */
export function greeting(name: string) {
	const h = new Date().getHours();
	const part = h < 12 ? "morning" : h < 17 ? "afternoon" : "evening";
	return `Good ${part}, ${name.split(" ")[0]}`;
}

export function initials(name: string) {
	return name
		.split(/\s+/)
		.filter(Boolean)
		.slice(0, 2)
		.map((p) => p[0]!.toUpperCase())
		.join("");
}

export const STATUS: Record<string, { label: string; badge: string }> = {
	pending: { label: "Pending", badge: "badge-warning" },
	delivered: { label: "Delivered", badge: "badge-success" },
	failed: { label: "Failed", badge: "badge-error" },
	open: { label: "Needs review", badge: "badge-warning" },
	accepted: { label: "Accepted", badge: "badge-success" },
	dismissed: { label: "Dismissed", badge: "badge-ghost" },
	active: { label: "Active", badge: "badge-success" },
	disabled: { label: "Disabled", badge: "badge-ghost" },
	// Whether an order's money has been turned in, and what became of a payment.
	unpaid: { label: "To turn in", badge: "badge-warning" },
	processing: { label: "Being paid", badge: "badge-info" },
	paid: { label: "Paid", badge: "badge-success" },
	success: { label: "Received", badge: "badge-success" },
	abandoned: { label: "Not completed", badge: "badge-ghost" },
};

/** The same, short, for charts and tight spaces. */
export const METHOD_SHORT: Record<string, string> = { paystack: "Online", manual: "Recorded", backfill: "Older orders" };

/** How a payment was made. */
export const METHOD: Record<string, string> = {
	paystack: "Online (Paystack)",
	manual: "Recorded by the office",
	backfill: "Marked paid (older orders)",
};

export const KIND: Record<string, string> = {
	opening: "Opening stock",
	issued: "Issued to agent",
	returned: "Returned to office",
	delivered: "Delivered",
	direct_sale: "Sold directly",
	adjustment: "Adjustment",
};

export const todayISO = () => new Date().toLocaleDateString("en-CA");
