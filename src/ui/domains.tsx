import { toast } from "./toast";

export interface DomainInfo {
	host: string;
	mode: "stub" | "hosted" | "form";
	dns: { state: "connected" | "elsewhere" | "none" | "unconfigured"; resolves_to: string[] } | null;
}

/** Where a domain must point, as set in Settings. */
export interface Edge {
	host: string;
	ip: string;
}

export const MODES: Record<DomainInfo["mode"], { label: string; short: string; help: string }> = {
	hosted: { label: "Domain only", short: "Hosted by us", help: "Point the domain at us and we serve the store. Nothing to paste or upload." },
	stub: { label: "Their own hosting", short: "Snippet", help: "The affiliate pastes a small snippet into a page on their own hosting." },
	form: { label: "Own page, own form", short: "Form connected", help: "The affiliate keeps their own page and design; only its order form sends orders here, with the bundles and prices read from the store." },
};

const DNS: Record<string, { label: string; badge: string; help: string }> = {
	connected: { label: "Pointed at us", badge: "badge-success", help: "The domain's DNS already leads here." },
	elsewhere: { label: "Points elsewhere", badge: "badge-warning", help: "The domain resolves, but not to us. Change its DNS record." },
	none: { label: "Not set up yet", badge: "badge-ghost", help: "The domain doesn't resolve yet. DNS changes can take a while to spread." },
	unconfigured: { label: "No connection address", badge: "badge-warning", help: "Set the connection address in Settings so affiliates know what to point at." },
};

export function ModeBadge({ mode }: { mode: DomainInfo["mode"] }) {
	return <span className={`badge badge-sm no-shape ${mode === "hosted" ? "badge-info" : "badge-ghost"}`} title={MODES[mode].help}>{MODES[mode].label}</span>;
}

export function DnsBadge({ dns }: { dns: DomainInfo["dns"] }) {
	if (!dns) return null;
	const d = DNS[dns.state] ?? DNS.none!;
	return <span className={`badge badge-sm ${d.badge}`} title={`${d.help}${dns.resolves_to.length ? ` It resolves to ${dns.resolves_to.join(", ")}.` : ""}`}>{d.label}</span>;
}

function Copy({ value }: { value: string }) {
	return <button type="button" className="font-mono underline decoration-dotted" title="Copy" onClick={() => navigator.clipboard?.writeText(value).then(() => toast.success("Copied"))}>{value}</button>;
}

/** The DNS records an affiliate (or the office for them) adds at their domain registrar. */
export function DnsInstructions({ host, edge, settingsLink }: { host: string; edge: Edge; settingsLink?: boolean }) {
	if (!edge.host && !edge.ip) {
		return <p className="text-xs text-warning">The connection address hasn’t been set yet{settingsLink ? <>: add it in <a className="link" href="/settings">Settings</a></> : <>: ask the office</>}, so there is nothing to point at.</p>;
	}
	return (
		<div className="text-xs">
			<p className="mb-2 text-base-content/70">At the registrar where <b>{host}</b> was bought, add one of these records, then wait for it to spread (usually minutes, sometimes hours):</p>
			<table className="table table-xs">
				<thead><tr><th>Domain</th><th>Record</th><th>Name</th><th>Points to</th></tr></thead>
				<tbody>
					{edge.host && <tr><td>A subdomain, like <span className="font-mono">store.example.com</span></td><td>CNAME</td><td className="font-mono">the subdomain (store)</td><td><Copy value={edge.host} /></td></tr>}
					{edge.ip && <tr><td>A bare domain, like <span className="font-mono">example.com</span></td><td>A</td><td className="font-mono">@</td><td><Copy value={edge.ip} /></td></tr>}
					{edge.host && edge.ip === "" && <tr><td>A bare domain</td><td>ALIAS or ANAME</td><td className="font-mono">@</td><td><Copy value={edge.host} /></td></tr>}
					{edge.host && <tr><td>Also the <span className="font-mono">www</span> version</td><td>CNAME</td><td className="font-mono">www</td><td><Copy value={edge.host} /></td></tr>}
				</tbody>
			</table>
		</div>
	);
}
