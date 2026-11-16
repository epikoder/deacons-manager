import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";

export interface Option {
	value: string;
	label: string;
	/** quieter text after the label, e.g. a state */
	hint?: string;
}

/**
 * A select you can type into. The list opens below the field (or above only when there is no room below),
 * is drawn outside any dialog so it is never clipped, and filters as you type. Arrow keys, Enter and Escape work.
 */
export function Combobox({ options, value, onChange, placeholder = "Choose…", ariaLabel, className = "", disabled }: {
	options: Option[];
	value: string;
	onChange: (value: string) => void;
	placeholder?: string;
	ariaLabel?: string;
	className?: string;
	disabled?: boolean;
}) {
	const [open, setOpen] = useState(false);
	const [q, setQ] = useState("");
	const [at, setAt] = useState(0);
	const [box, setBox] = useState<{ left: number; width: number; top?: number; bottom?: number; max: number } | null>(null);
	const field = useRef<HTMLInputElement>(null);
	const list = useRef<HTMLUListElement>(null);

	const chosen = options.find((o) => o.value === value);
	const needle = q.trim().toLowerCase();
	const shown = useMemo(() => options.filter((o) => !needle || `${o.label} ${o.hint ?? ""}`.toLowerCase().includes(needle)), [options, needle]);

	const place = () => {
		const r = field.current?.getBoundingClientRect();
		if (!r) return;
		const below = window.innerHeight - r.bottom - 12;
		const above = r.top - 12;
		const up = below < 180 && above > below;
		setBox(up ? { left: r.left, width: r.width, bottom: window.innerHeight - r.top + 4, max: Math.min(280, above) } : { left: r.left, width: r.width, top: r.bottom + 4, max: Math.min(280, below) });
	};
	useLayoutEffect(() => {
		if (!open) return;
		place();
		window.addEventListener("resize", place);
		window.addEventListener("scroll", place, true);
		return () => {
			window.removeEventListener("resize", place);
			window.removeEventListener("scroll", place, true);
		};
	}, [open]);
	useEffect(() => setAt(0), [needle]);
	useEffect(() => {
		list.current?.children[at]?.scrollIntoView({ block: "nearest" });
	}, [at, open]);

	const close = () => {
		setOpen(false);
		setQ("");
	};
	const pick = (o: Option) => {
		onChange(o.value);
		close();
	};

	return (
		<div className={`relative ${className}`}>
			<input
				ref={field}
				className="input input-sm w-full pr-7"
				role="combobox"
				aria-expanded={open}
				aria-label={ariaLabel}
				aria-autocomplete="list"
				disabled={disabled}
				placeholder={open && chosen ? chosen.label : placeholder}
				value={open ? q : chosen ? chosen.label + (chosen.hint ? ` · ${chosen.hint}` : "") : ""}
				onFocus={() => setOpen(true)}
				onClick={() => setOpen(true)}
				onBlur={() => setTimeout(close, 120)}
				onChange={(e) => {
					setQ(e.target.value);
					setOpen(true);
				}}
				onKeyDown={(e) => {
					if (e.key === "ArrowDown") (e.preventDefault(), setOpen(true), setAt((i) => Math.min(shown.length - 1, i + 1)));
					else if (e.key === "ArrowUp") (e.preventDefault(), setAt((i) => Math.max(0, i - 1)));
					else if (e.key === "Enter" && open) (e.preventDefault(), shown[at] && pick(shown[at]!));
					else if (e.key === "Escape" && open) (e.stopPropagation(), close());
				}}
			/>
			<span aria-hidden className="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-[10px] opacity-60">▾</span>
			{open && box && createPortal(
				<ul
					ref={list}
					role="listbox"
					className="fixed z-[1100] overflow-y-auto rounded-box border border-base-300 bg-base-100 p-1 shadow-lg"
					style={{ left: box.left, width: Math.max(box.width, 200), top: box.top, bottom: box.bottom, maxHeight: box.max }}
					onMouseDown={(e) => e.preventDefault()}
				>
					{shown.map((o, i) => (
						<li key={o.value} role="option" aria-selected={o.value === value}>
							<button type="button" className={`flex w-full items-center justify-between gap-3 rounded-box px-2.5 py-1.5 text-left text-sm ${i === at ? "bg-base-200" : ""} ${o.value === value ? "font-semibold" : ""}`} onMouseEnter={() => setAt(i)} onClick={() => pick(o)}>
								<span>{o.label}</span>
								{o.hint && <span className="text-xs text-base-content/60">{o.hint}</span>}
							</button>
						</li>
					))}
					{!shown.length && <li className="px-2.5 py-2 text-xs text-base-content/60">Nothing matches “{q}”.</li>}
				</ul>,
				document.body,
			)}
		</div>
	);
}
