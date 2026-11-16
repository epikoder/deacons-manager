import { useSyncExternalStore } from "react";
import { navigate } from "vike/client/router";
import { signOut, stored, subscribe, type Portal, type Who } from "./client";

export function useSession(): { user: Who; kind: Portal } | null {
	const s = useSyncExternalStore(subscribe, stored, () => null);
	return s ? { user: s.user, kind: s.user.kind } : null;
}

export const HOME: Record<Portal, string> = { office: "/", agent: "/agent", affiliate: "/affiliate" };

/** Each portal has its own sign-in page. */
export const LOGIN: Record<Portal, string> = { office: "/login", agent: "/agent-login", affiliate: "/affiliate-login" };

/** Mirrors the server's rule: `*`, `area.*`, `area.write` (which implies read) or `area.read`. */
export function allows(perms: string[] | undefined, area: string, write = false): boolean {
	return !!perms?.some((p) => p === "*" || p === `${area}.*` || p === `${area}.write` || (!write && p === `${area}.read`));
}

export function useCan() {
	const s = useSession();
	return (area: string, write = false) => s?.kind === "office" && allows(s.user.permissions, area, write);
}

export async function leave() {
	const kind = stored()?.user.kind ?? "office";
	await signOut();
	await navigate(LOGIN[kind]);
}

/** Sends visitors to the right place: sign-in if nobody is signed in, their own home if it's the wrong portal. */
export function useGuard(kind: Portal): Who | null {
	const s = useSession();
	if (typeof window === "undefined") return null;
	if (!s) {
		void navigate(LOGIN[kind]);
		return null;
	}
	if (s.kind !== kind) {
		void navigate(HOME[s.kind]);
		return null;
	}
	return s.user;
}
