import { useState, type ReactNode } from "react";
import { usePageContext } from "vike-react/usePageContext";
import { useCan, useGuard } from "@/api/session";
import { Icon } from "@/ui/icons";
import { Brand, Loading, UserMenu } from "./common";

const NAV: { href: string; label: string; icon: string; area: string; group: string }[] = [
	{ href: "/", label: "Overview", icon: "home", area: "dashboard", group: "Distribution" },
	{ href: "/orders", label: "Orders", icon: "orders", area: "orders", group: "Distribution" },
	{ href: "/agents", label: "Agents", icon: "agents", area: "agents", group: "Distribution" },
	{ href: "/stock", label: "Stock", icon: "stock", area: "stock", group: "Distribution" },
	{ href: "/payments", label: "Payments", icon: "wallet", area: "payments", group: "Distribution" },
	{ href: "/affiliates", label: "Affiliates", icon: "affiliates", area: "affiliates", group: "Affiliates" },
	{ href: "/storefronts", label: "Storefronts", icon: "store", area: "storefronts", group: "Affiliates" },
	{ href: "/exports", label: "Exports", icon: "download", area: "exports", group: "Records" },
	{ href: "/activity", label: "Activity log", icon: "activity", area: "audit", group: "Records" },
	{ href: "/settings", label: "Settings", icon: "settings", area: "settings", group: "Office" },
	{ href: "/team", label: "Team", icon: "team", area: "team", group: "Office" },
];

export function OfficeShell({ children }: { children: ReactNode }) {
	const user = useGuard("office");
	const can = useCan();
	const { urlPathname } = usePageContext();
	const [open, setOpen] = useState(false);
	if (!user) return <Loading />;
	const items = NAV.filter((n) => can(n.area));
	const active = (href: string) => (href === "/" ? urlPathname === "/" : urlPathname.startsWith(href));
	const current = NAV.find((n) => active(n.href));
	const allowedHere = !current || can(current.area);
	const groups = [...new Set(items.map((i) => i.group))];

	const rail = (
		<nav className="flex h-full flex-col gap-4 overflow-y-auto border-r border-base-300 bg-base-200 p-4">
			<div className="px-2 py-2">
				<Brand />
			</div>
			{groups.map((g) => (
				<div key={g} className="flex flex-col gap-1">
					<span className="px-3 text-xs font-semibold text-base-content/50">{g}</span>
					{items
						.filter((i) => i.group === g)
						.map((i) => (
							<a key={i.href} href={i.href} onClick={() => setOpen(false)} className={`flex items-center gap-3 rounded-full px-3 py-2 text-sm font-semibold transition ${active(i.href) ? "border border-base-300 bg-base-100 text-base-content" : "border border-transparent text-[#4a4d55] hover:bg-base-100 hover:text-base-content"}`} aria-current={active(i.href) ? "page" : undefined}>
								<Icon name={i.icon} className={`size-5 ${active(i.href) ? "text-primary" : ""}`} />
								{i.label}
							</a>
						))}
				</div>
			))}
		</nav>
	);

	return (
		<div className="min-h-dvh bg-base-200">
			<aside className="fixed inset-y-0 left-0 z-20 hidden w-60 lg:block">{rail}</aside>
			{open && (
				<div className="fixed inset-0 z-30 lg:hidden">
					<div className="absolute inset-0 bg-[#171719]/40" onClick={() => setOpen(false)} />
					<aside className="absolute inset-y-0 left-0 w-64">{rail}</aside>
				</div>
			)}
			<div className="lg:pl-60">
				<header className="sticky top-0 z-10 flex h-16 items-center gap-2 border-b border-base-300/50 bg-base-100 px-4 sm:px-6">
					<button className="btn btn-ghost btn-circle btn-sm lg:hidden" onClick={() => setOpen(true)} aria-label="Open menu">
						<Icon name="menu" />
					</button>
					<h2 className="disp flex-1 text-xl">{current?.label ?? "Deacons"}</h2>
					<UserMenu user={user} />
				</header>
				<main id="page-content" className="min-h-[calc(100dvh-4rem)]">
					<div className="flex flex-col gap-5 p-6">
						{allowedHere ? (
							children
						) : (
							<div className="card-box mx-auto max-w-md p-8 text-center">
								<h2 className="disp text-2xl">Your role can’t open this page</h2>
								<p className="mt-2 text-sm text-base-content/60">It needs the “{current?.area}.read” permission. Ask an owner if you should have it.</p>
							</div>
						)}
					</div>
				</main>
			</div>
		</div>
	);
}
