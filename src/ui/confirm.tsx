import { useState, useSyncExternalStore, type ReactNode } from "react";

export interface ConfirmOptions {
	title: string;
	message?: ReactNode;
	confirmText?: string;
	destructive?: boolean;
	/** Ask for a reason; it is required unless `optional`. */
	reason?: { label?: string; optional?: boolean };
}

interface Pending extends ConfirmOptions {
	resolve: (v: { reason: string } | null) => void;
}

let current: Pending | null = null;
const subs = new Set<() => void>();
const emit = () => subs.forEach((s) => s());

/** Every irreversible or access-changing step goes through here. Resolves `{ reason }` or null. */
export function confirmAction(o: ConfirmOptions): Promise<{ reason: string } | null> {
	return new Promise((resolve) => {
		current = { ...o, resolve };
		emit();
	});
}

export function ConfirmHost() {
	const p = useSyncExternalStore(
		(cb) => {
			subs.add(cb);
			return () => subs.delete(cb);
		},
		() => current,
		() => current,
	);
	const [reason, setReason] = useState("");
	if (!p) return null;
	const close = (v: { reason: string } | null) => {
		p.resolve(v);
		current = null;
		setReason("");
		emit();
	};
	const blocked = !!p.reason && !p.reason.optional && !reason.trim();
	return (
		<dialog className="modal modal-open" onClick={(e) => e.target === e.currentTarget && close(null)} onKeyDown={(e) => e.key === "Escape" && close(null)}>
			<div className="modal-box max-w-md">
				<h3>{p.title}</h3>
				{p.message && <div className="py-3 text-sm text-base-content/70">{p.message}</div>}
				{p.reason && (
					<label className="mt-2 block text-xs font-medium">
						{p.reason.label ?? "Reason"}
						<textarea autoFocus className="textarea textarea-sm mt-1 w-full" rows={3} value={reason} onChange={(e) => setReason(e.target.value)} />
					</label>
				)}
				<div className="modal-action">
					<button className="btn btn-ghost btn-sm" onClick={() => close(null)}>
						Cancel
					</button>
					<button className={`btn btn-sm ${p.destructive ? "btn-error" : "btn-primary"}`} disabled={blocked} onClick={() => close({ reason: reason.trim() })}>
						{p.confirmText ?? "Confirm"}
					</button>
				</div>
			</div>
		</dialog>
	);
}
