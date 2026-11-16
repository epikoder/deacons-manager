import { useState, type ReactNode } from "react";
import { post } from "@/api/client";
import { leave } from "@/api/session";
import { Field } from "@/ui/kit";
import { Icon } from "@/ui/icons";
import { initials } from "@/ui/format";
import { Modal } from "@/ui/modal";
import { fail, toast } from "@/ui/toast";
import type { Who } from "@/api/client";
import logoUrl from "@assets/logo.png";

export function Brand({ small }: { small?: boolean }) {
	return (
		<a href="/" className="flex items-center gap-3">
			<img src={logoUrl} alt="" className={small ? "size-8" : "size-10"} />
			<span className="leading-none">
				<span className="disp block text-[17px]">Deacons</span>
				<span className="text-[11px] opacity-60">Publishers</span>
			</span>
		</a>
	);
}

export function UserMenu({ user }: { user: Who }) {
	const [changing, setChanging] = useState(false);
	return (
		<div className="flex items-center gap-1">
			<div className="dropdown dropdown-end">
				<button tabIndex={0} className="btn btn-ghost btn-sm gap-2 rounded-full px-2" aria-label="Account menu">
					<span className="grid size-7 place-items-center rounded-full bg-primary text-xs font-bold text-primary-content">{initials(user.name)}</span>
					<span className="hidden max-w-32 truncate text-sm sm:inline">{user.name}</span>
				</button>
				<ul tabIndex={0} className="menu dropdown-content z-30 mt-2 w-60 rounded-box bg-base-100 p-2 shadow-lg ring-1 ring-base-300">
					<li className="menu-title normal-case">
						<span className="block truncate text-sm font-semibold text-base-content">{user.name}</span>
						<span className="block truncate text-xs font-normal">{user.email}</span>
						{user.role_label && <span className="badge badge-sm mt-1">{user.role_label}</span>}
					</li>
					<li>
						<button onClick={() => setChanging(true)}>Change password</button>
					</li>
					<li>
						<button onClick={() => void leave()}>
							<Icon name="out" className="size-4" /> Sign out
						</button>
					</li>
				</ul>
			</div>
			{changing && <ChangePassword onClose={() => setChanging(false)} />}
		</div>
	);
}

function ChangePassword({ onClose }: { onClose: () => void }) {
	const [cur, setCur] = useState("");
	const [next, setNext] = useState("");
	const [busy, setBusy] = useState(false);
	const save = async () => {
		setBusy(true);
		try {
			await post("/auth/password", { current_password: cur, new_password: next });
			toast.success("Password changed — other devices are signed out");
			onClose();
		} catch (e) {
			fail(e);
		} finally {
			setBusy(false);
		}
	};
	return (
		<Modal
			title="Change password"
			onClose={onClose}
			actions={
				<>
					<button className="btn btn-ghost btn-sm" onClick={onClose}>
						Cancel
					</button>
					<button className="btn btn-primary btn-sm" disabled={busy || !cur || next.length < 8} onClick={() => void save()}>
						{busy && <span className="loading loading-spinner loading-xs" />}Save
					</button>
				</>
			}
		>
			<Field label="Current password">
				<input type="password" className="input input-sm w-full" value={cur} onChange={(e) => setCur(e.target.value)} autoComplete="current-password" />
			</Field>
			<Field label="New password" hint="At least 8 characters.">
				<input type="password" className="input input-sm w-full" value={next} onChange={(e) => setNext(e.target.value)} autoComplete="new-password" />
			</Field>
		</Modal>
	);
}

export function Loading({ children }: { children?: ReactNode }) {
	return (
		<div className="grid min-h-dvh place-items-center bg-base-200">
			<span className="loading loading-spinner loading-md" />
			{children}
		</div>
	);
}
