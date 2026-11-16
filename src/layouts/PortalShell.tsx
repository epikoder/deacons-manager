import type { ReactNode } from "react";
import { usePageContext } from "vike-react/usePageContext";
import type { Portal } from "@/api/client";
import { useGuard } from "@/api/session";
import { Icon } from "@/ui/icons";
import { Brand, Loading, UserMenu } from "./common";

export interface PortalNav {
	href: string;
	label: string;
	icon: string;
}

/** The agent and affiliate shells: a top bar, and tabs along the bottom on phones. */
export function PortalShell({ kind, nav, children }: { kind: Portal; nav: PortalNav[]; children: ReactNode }) {
	const user = useGuard(kind);
	const { urlPathname } = usePageContext();
	if (!user) return <Loading />;
	const active = (href: string) => (href === `/${kind}` ? urlPathname === href : urlPathname.startsWith(href));
	return (
		<div className="min-h-dvh bg-base-200 pb-20 sm:pb-0">
			<header className="sticky top-0 z-10 border-b border-base-300/50 bg-base-100">
				<div className="mx-auto flex h-16 max-w-5xl items-center gap-4 px-4 sm:px-6">
					<Brand small />
					<nav className="ml-4 hidden gap-1 sm:flex">
						{nav.map((n) => (
							<a key={n.href} href={n.href} className={`rounded-full px-4 py-2 text-sm font-semibold ${active(n.href) ? "bg-accent text-accent-content" : "text-[#4a4d55] hover:bg-base-200"}`}>
								{n.label}
							</a>
						))}
					</nav>
					<div className="ml-auto">
						<UserMenu user={user} />
					</div>
				</div>
			</header>
			<main id="page-content" className="mx-auto max-w-5xl">
				<div className="flex flex-col gap-5 p-4 sm:p-6">{children}</div>
			</main>
			<nav className="fixed inset-x-0 bottom-0 z-10 flex border-t border-base-300 bg-base-100 sm:hidden">
				{nav.map((n) => (
					<a key={n.href} href={n.href} className={`flex flex-1 flex-col items-center gap-1 py-2 text-[11px] font-semibold ${active(n.href) ? "text-primary" : "text-base-content/60"}`}>
						<Icon name={n.icon} />
						{n.label}
					</a>
				))}
			</nav>
		</div>
	);
}
