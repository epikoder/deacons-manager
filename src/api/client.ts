// The only way the dashboard talks to anything: the Deacons server. Every
// answer is `{ status, data }` or `{ status: "failed", error }`; a 401 tries
// the refresh token once, and if that fails the person is sent to sign in.

export type Portal = "office" | "agent" | "affiliate";

const BASE: string = (import.meta.env.VITE_API_URL as string | undefined) ?? (import.meta.env.DEV ? "http://localhost:8090" : "");

/** The server's address as an absolute URL (previews load the storefront script from it). */
export const apiBase = () => new URL(BASE || "/", typeof location === "undefined" ? "http://localhost" : location.href).href.replace(/\/$/, "");

export class ApiError extends Error {
	constructor(
		message: string,
		public status: number,
		public name_: string = "Error",
	) {
		super(message);
	}
}

export interface Tokens {
	access: string;
	refresh: string;
}

export interface Who {
	kind: Portal;
	name: string;
	email: string;
	role?: string;
	role_label?: string;
	permissions?: string[];
	[k: string]: unknown;
}

const KEY = "deacons.session";

export interface Stored {
	tokens: Tokens;
	user: Who;
}

let memory: Stored | null | undefined;
const listeners = new Set<() => void>();

function read(): Stored | null {
	if (memory !== undefined) return memory;
	try {
		const raw = localStorage.getItem(KEY);
		memory = raw ? (JSON.parse(raw) as Stored) : null;
	} catch {
		memory = null;
	}
	return memory;
}

export function stored(): Stored | null {
	return typeof window === "undefined" ? null : read();
}

export function setStored(s: Stored | null) {
	memory = s;
	try {
		if (s) localStorage.setItem(KEY, JSON.stringify(s));
		else localStorage.removeItem(KEY);
	} catch {
		/* private window: the session lives until the tab closes */
	}
	listeners.forEach((l) => l());
}

export function subscribe(l: () => void) {
	listeners.add(l);
	return () => {
		listeners.delete(l);
	};
}

let refreshing: Promise<boolean> | null = null;

async function refresh(): Promise<boolean> {
	const s = read();
	if (!s) return false;
	refreshing ??= (async () => {
		try {
			const r = await fetch(`${BASE}/auth/refresh`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ refresh: s.tokens.refresh }) });
			const j = await r.json();
			if (!r.ok || j.status !== "success") return false;
			setStored({ ...s, tokens: j.data.tokens ?? j.data });
			return true;
		} catch {
			return false;
		} finally {
			setTimeout(() => (refreshing = null), 0);
		}
	})();
	return refreshing;
}

async function send(method: string, path: string, body: unknown, retry: boolean, raw?: string): Promise<Response> {
	const s = read();
	const headers: Record<string, string> = {};
	if (body !== undefined) headers["content-type"] = raw ?? "application/json";
	if (s) headers.authorization = `Bearer ${s.tokens.access}`;
	let res: Response;
	try {
		res = await fetch(`${BASE}${path}`, { method, headers, body: body === undefined ? undefined : raw ? (body as BodyInit) : JSON.stringify(body) });
	} catch {
		throw new ApiError("Couldn't reach the server. Check your connection and try again.", 0, "Network");
	}
	if (res.status === 401 && retry && s && !path.startsWith("/auth/")) {
		if (await refresh()) return send(method, path, body, false, raw);
		setStored(null);
	}
	return res;
}

async function failure(res: Response): Promise<ApiError> {
	let message = `Something went wrong (${res.status})`;
	let name = "Error";
	try {
		const j = await res.json();
		message = j?.error?.message ?? message;
		name = j?.error?.name ?? name;
	} catch {
		/* not JSON */
	}
	return new ApiError(message, res.status, name);
}

export async function api<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
	const res = await send(method, path, body, true);
	if (!res.ok) throw await failure(res);
	const j = await res.json();
	return j.data as T;
}

/** Sends a file as it is (not JSON). */
export async function putFile<T = unknown>(path: string, bytes: Uint8Array<ArrayBuffer>, type: string): Promise<T> {
	const res = await send("PUT", path, bytes, true, type);
	if (!res.ok) throw await failure(res);
	return (await res.json()).data as T;
}

export const get = <T>(path: string) => api<T>("GET", path);
export const post = <T = unknown>(path: string, body: unknown = {}) => api<T>("POST", path, body);
export const put = <T = unknown>(path: string, body: unknown) => api<T>("PUT", path, body);
export const patch = <T = unknown>(path: string, body: unknown) => api<T>("PATCH", path, body);
export const del = <T = unknown>(path: string) => api<T>("DELETE", path);

export function qs(params: Record<string, string | number | boolean | undefined | null>): string {
	const p = new URLSearchParams();
	for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== "") p.set(k, String(v));
	const s = p.toString();
	return s ? `?${s}` : "";
}

/** Downloads a CSV the server builds (records out). */
export async function download(path: string, fallbackName: string): Promise<void> {
	const res = await send("GET", path, undefined, true);
	if (!res.ok) throw await failure(res);
	const cd = res.headers.get("content-disposition") ?? "";
	const name = /filename="?([^";]+)"?/.exec(cd)?.[1] ?? fallbackName;
	const url = URL.createObjectURL(await res.blob());
	const a = document.createElement("a");
	a.href = url;
	a.download = name;
	document.body.appendChild(a);
	a.click();
	a.remove();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function signIn(portal: Portal, email: string, password: string): Promise<Who> {
	const res = await fetch(`${BASE}/auth/login`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ portal, email, password }) }).catch(() => {
		throw new ApiError("Couldn't reach the server. Check your connection and try again.", 0, "Network");
	});
	if (!res.ok) throw await failure(res);
	const j = (await res.json()).data;
	setStored({ tokens: j.tokens, user: { ...j.user, kind: j.kind } });
	return { ...j.user, kind: j.kind };
}

export async function signOut() {
	try {
		await send("POST", "/auth/logout", {}, false);
	} catch {
		/* signing out locally is enough */
	}
	setStored(null);
}
