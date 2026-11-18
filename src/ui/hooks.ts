import { useCallback, useEffect, useRef, useState } from "react";
import { usePageContext } from "vike-react/usePageContext";

export interface Query<T> {
	data: T | undefined;
	loading: boolean;
	error: string | undefined;
	reload: () => void;
	setData: (v: T) => void;
}

/** Loads on mount and whenever `deps` change; keeps the last answer on screen while refreshing. */
export function useQuery<T>(load: () => Promise<T>, deps: unknown[]): Query<T> {
	const [data, setData] = useState<T>();
	const [loading, setLoading] = useState(true);
	const [error, setError] = useState<string>();
	const seq = useRef(0);
	const [tick, setTick] = useState(0);
	useEffect(() => {
		const mine = ++seq.current;
		setLoading(true);
		load()
			.then((d) => {
				if (mine === seq.current) {
					setData(d);
					setError(undefined);
				}
			})
			.catch((e: unknown) => mine === seq.current && setError(e instanceof Error ? e.message : "Something went wrong"))
			.finally(() => mine === seq.current && setLoading(false));
		// eslint-disable-next-line react-hooks/exhaustive-deps
	}, [...deps, tick]);
	const reload = useCallback(() => setTick((t) => t + 1), []);
	return { data, loading, error, reload, setData };
}

export function useDebounced<T>(value: T, ms = 300): T {
	const [v, setV] = useState(value);
	useEffect(() => {
		const t = setTimeout(() => setV(value), ms);
		return () => clearTimeout(t);
	}, [value, ms]);
	return v;
}

export function useTitle(title: string) {
	useEffect(() => {
		document.title = `${title} · Deacons`;
	}, [title]);
}

/** Runs an async action with a busy flag and reports failures as a toast. */
export function useAction() {
	const [busy, setBusy] = useState(false);
	const run = useCallback(async <T,>(fn: () => Promise<T>, onError: (e: unknown) => void): Promise<T | undefined> => {
		setBusy(true);
		try {
			return await fn();
		} catch (e) {
			onError(e);
			return undefined;
		} finally {
			setBusy(false);
		}
	}, []);
	return { busy, run };
}

/** True when `now` differs from `then` (compared by value). Save buttons use it so they only light up after an edit. */
export function changed(now: unknown, then: unknown): boolean {
	return JSON.stringify(now) !== JSON.stringify(then);
}

/** The `@id` of a detail page, read from the address. Each detail page is prerendered once, as `/<section>/_`, and the
 * host serves that one page for every id, so `routeParams` would say `_`; in the browser `urlPathname` is the real address. */
export function useRouteId(): string {
	return usePageContext().urlPathname.split("/").filter(Boolean).at(-1) ?? "";
}
