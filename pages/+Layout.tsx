import "./tailwind.css";
import type { ReactNode } from "react";
import { ConfirmHost } from "@/ui/confirm";
import { ToastHost } from "@/ui/toast";

// Every page: the stylesheet, and the two hosts that confirm steps and report outcomes.
export default function Root({ children }: { children: ReactNode }) {
	return (
		<>
			{children}
			<ConfirmHost />
			<ToastHost />
		</>
	);
}
