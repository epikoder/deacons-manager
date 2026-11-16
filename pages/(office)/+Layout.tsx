import type { ReactNode } from "react";
import { OfficeShell } from "@/layouts/OfficeShell";

export default function Layout({ children }: { children: ReactNode }) {
	return <OfficeShell>{children}</OfficeShell>;
}
