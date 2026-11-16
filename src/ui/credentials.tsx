import { Modal } from "./modal";
import { toast } from "./toast";

/** A generated password is shown once, here. */
export function Credentials({ who, onClose }: { who: { email: string; password: string }; onClose: () => void }) {
	return (
		<Modal title="Share these with them now" onClose={onClose} actions={<button className="btn btn-primary btn-sm" onClick={onClose}>Done</button>}>
			<p className="text-sm text-base-content/70">The password is shown only this once.</p>
			<dl className="kv"><dt>Email</dt><dd className="font-mono">{who.email}</dd><dt>Password</dt><dd className="font-mono font-bold">{who.password}</dd></dl>
			<button className="btn btn-sm w-fit" onClick={() => navigator.clipboard?.writeText(`${who.email}\n${who.password}`).then(() => toast.success("Copied"))}>Copy both</button>
		</Modal>
	);
}
