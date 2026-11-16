import { useState, type ReactNode } from "react";
import { navigate } from "vike/client/router";
import { signIn, type Portal } from "@/api/client";
import { HOME, useSession } from "@/api/session";
import logoUrl from "@assets/logo.png";

export interface Demo {
	label: string;
	email: string;
	password: string;
}

/** The credentials of a seeded demo, shown only when the dashboard is built with VITE_DEMO=1. */
const DEMO = import.meta.env.VITE_DEMO === "1";

/** One portal's sign-in form. Each portal has its own page, copy and look. */
export function LoginForm({ portal, title, lead, emailLabel, button, aside, demo }: { portal: Portal; title: string; lead: string; emailLabel: string; button: string; aside?: ReactNode; demo?: Demo[] }) {
	const session = useSession();
	const [email, setEmail] = useState("");
	const [password, setPassword] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");
	if (session && typeof window !== "undefined") void navigate(HOME[session.kind]);

	const submit = async (e: React.FormEvent) => {
		e.preventDefault();
		setBusy(true);
		setError("");
		try {
			const who = await signIn(portal, email.trim(), password);
			await navigate(HOME[who.kind]);
		} catch (err) {
			setError(err instanceof Error ? err.message : "Couldn’t sign in");
		} finally {
			setBusy(false);
		}
	};

	return (
		<main id="page-content" className="grid min-h-dvh place-items-center bg-base-200 p-4">
			<div className="w-full max-w-sm">
				<form onSubmit={submit} className="card-box p-8">
					<img src={logoUrl} alt="Deacons Publishers" className="mx-auto size-16" />
					<h1 className="disp mt-4 text-center text-3xl">{title}</h1>
					<p className="mb-6 mt-1 text-center text-sm text-base-content/60">{lead}</p>
					<div className="flex flex-col gap-4">
						<label className="text-sm font-medium">
							{emailLabel}
							<input className="input mt-1 w-full" type="email" autoComplete="username" required value={email} onChange={(e) => setEmail(e.target.value)} />
						</label>
						<label className="text-sm font-medium">
							Password
							<input className="input mt-1 w-full" type="password" autoComplete="current-password" required value={password} onChange={(e) => setPassword(e.target.value)} />
						</label>
						{error && <p role="alert" className="text-sm text-error">{error}</p>}
						<button className="btn btn-primary mt-1" disabled={busy}>
							{busy && <span className="loading loading-spinner loading-xs" />}
							{button}
						</button>
					</div>
				</form>
				{aside && <p className="mt-4 text-center text-sm text-base-content/60">{aside}</p>}
				{DEMO && demo && (
					<div className="card-box mt-4 p-5">
						<p className="text-sm font-semibold">Demo accounts</p>
						<ul className="mt-2 flex flex-col gap-1">
							{demo.map((d) => (
								<li key={d.email}>
									<button type="button" className="flex w-full items-center justify-between gap-3 rounded-box px-3 py-2 text-left text-sm hover:bg-base-200" onClick={() => { setEmail(d.email); setPassword(d.password); }}>
										<span className="font-medium">{d.label}</span>
										<span className="truncate text-xs text-base-content/60">{d.email}</span>
									</button>
								</li>
							))}
						</ul>
						<p className="mt-2 text-xs text-base-content/60">Click one to fill the form.</p>
					</div>
				)}
			</div>
		</main>
	);
}
