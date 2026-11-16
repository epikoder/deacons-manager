import { useEffect, useState } from "react";
import { get } from "@/api/client";

let cache: string[] | undefined;

export function useSubjects(path = "/api/subjects"): string[] {
	const [list, setList] = useState<string[]>(cache ?? []);
	useEffect(() => {
		if (cache) return;
		get<string[]>(path)
			.then((l) => {
				cache = l;
				setList(l);
			})
			.catch(() => undefined);
	}, [path]);
	return list;
}

export type Books = Record<string, number>;

export const booksText = (b: Books | null | undefined) =>
	Object.entries(b ?? {})
		.filter(([, n]) => n > 0)
		.map(([k, n]) => `${k} ×${n}`)
		.join(", ") || "—";

/** The books of an order as small pills, each with its count. */
export function BookPills({ books }: { books: Books | null | undefined }) {
	const rows = Object.entries(books ?? {}).filter(([, n]) => n > 0);
	if (!rows.length) return <>—</>;
	return (
		<span className="flex flex-wrap gap-1.5">
			{rows.map(([k, n]) => (
				<span key={k} className="inline-flex items-center gap-1 rounded-full bg-base-200 px-2.5 py-0.5 text-xs font-medium">
					{k}
					<span className="rounded-full bg-base-300 px-1.5 text-[10px] font-semibold tabular-nums">×{n}</span>
				</span>
			))}
		</span>
	);
}

export const booksTotal = (b: Books | null | undefined) => Object.values(b ?? {}).reduce((a, n) => a + (n || 0), 0);

/** A list of the books with a count each; only the ones with a count are kept. */
export function BooksEditor({ value, onChange, subjects }: { value: Books; onChange: (b: Books) => void; subjects: string[] }) {
	const set = (k: string, n: number) => {
		const next = { ...value };
		if (n > 0) next[k] = n;
		else delete next[k];
		onChange(next);
	};
	return (
		<div className="grid max-h-64 grid-cols-1 gap-x-4 gap-y-1 overflow-y-auto rounded-box border border-base-300 p-3 sm:grid-cols-2">
			{subjects.map((s) => (
				<label key={s} className="flex items-center justify-between gap-2 text-xs">
					<span className={value[s] ? "font-semibold" : "text-base-content/70"}>{s}</span>
					<input type="number" min={0} max={1000} className="input input-xs w-16" value={value[s] ?? ""} placeholder="0" onChange={(e) => set(s, Math.max(0, Math.floor(Number(e.target.value) || 0)))} />
				</label>
			))}
		</div>
	);
}
