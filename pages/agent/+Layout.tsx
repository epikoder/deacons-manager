import type { ReactNode } from "react";
import { PortalShell } from "@/layouts/PortalShell";

export default function Layout({ children }: { children: ReactNode }) {
	return (
		<PortalShell
			kind="agent"
			nav={[
				{ href: "/agent", label: "Deliveries", icon: "truck" },
				{ href: "/agent/stock", label: "My stock", icon: "stock" },
				{ href: "/agent/payments", label: "Payments", icon: "wallet" },
			]}
		>
			{children}
		</PortalShell>
	);
}
