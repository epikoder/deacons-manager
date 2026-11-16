import type { ReactNode } from "react";
import { PortalShell } from "@/layouts/PortalShell";

export default function Layout({ children }: { children: ReactNode }) {
	return (
		<PortalShell
			kind="affiliate"
			nav={[
				{ href: "/affiliate", label: "Overview", icon: "home" },
				{ href: "/affiliate/orders", label: "Orders", icon: "orders" },
				{ href: "/affiliate/store", label: "My store", icon: "store" },
			]}
		>
			{children}
		</PortalShell>
	);
}
