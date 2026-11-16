import type { ReactNode } from "react";

/** A dialog in place of a side pane. Closes on the backdrop and Escape. */
export function Modal({ title, onClose, children, wide, huge, actions }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean; huge?: boolean; actions?: ReactNode }) {
	return (
		<dialog className="modal modal-open" onClick={(e) => e.target === e.currentTarget && onClose()} onKeyDown={(e) => e.key === "Escape" && onClose()}>
			<div className={`modal-box ${huge ? "w-[min(96vw,1280px)] max-w-none" : wide ? "max-w-3xl" : "max-w-md"} max-h-[92vh]`}>
				<h3 className="mb-3">{title}</h3>
				<div className="flex flex-col gap-3">{children}</div>
				{actions && <div className="modal-action">{actions}</div>}
			</div>
		</dialog>
	);
}
