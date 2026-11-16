import { useSyncExternalStore } from "react";

type Kind = "success" | "error" | "info";
interface Item {
	id: number;
	kind: Kind;
	text: string;
}

let items: Item[] = [];
let seq = 0;
const subs = new Set<() => void>();
const emit = () => subs.forEach((s) => s());

function push(kind: Kind, text: string, ms: number) {
	const id = ++seq;
	items = [...items, { id, kind, text }];
	emit();
	setTimeout(() => {
		items = items.filter((i) => i.id !== id);
		emit();
	}, ms);
}

export const toast = {
	success: (t: string) => push("success", t, 3000),
	error: (t: string) => push("error", t, 5000),
	info: (t: string) => push("info", t, 3500),
};

/** Shows a failure from the server (or anything thrown) as a toast. */
export function fail(e: unknown) {
	toast.error(e instanceof Error ? e.message : "Something went wrong");
}

export function ToastHost() {
	const list = useSyncExternalStore(
		(cb) => {
			subs.add(cb);
			return () => subs.delete(cb);
		},
		() => items,
		() => items,
	);
	return (
		<div className="toast toast-end toast-bottom z-[60]" aria-live="polite">
			{list.map((i) => (
				<div key={i.id} className={`alert alert-${i.kind} arrive text-sm`}>
					<span>{i.text}</span>
				</div>
			))}
		</div>
	);
}
