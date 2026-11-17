// Paystack's checkout, opened in the browser for a payment the server has already started. The server holds the
// secret key and starts the payment; all the browser gets is the code that opens that one payment's checkout.
// Whether the money arrived is never taken from here: the server asks Paystack itself.

interface Callbacks {
	onSuccess?: (tx: unknown) => void;
	onCancel?: () => void;
	onError?: (e: { message?: string } | string) => void;
}
interface Popup {
	resumeTransaction: (accessCode: string, callbacks?: Callbacks) => void;
}

declare global {
	interface Window {
		PaystackPop?: new () => Popup;
	}
}

const SRC = "https://js.paystack.co/v2/inline.js";
let loading: Promise<void> | undefined;

/** Loads Paystack's script once, on the first payment (not on every page). */
export function loadPaystack(): Promise<void> {
	if (typeof window === "undefined") return Promise.reject(new Error("no window"));
	if (window.PaystackPop) return Promise.resolve();
	loading ??= new Promise<void>((resolve, reject) => {
		const s = document.createElement("script");
		s.src = SRC;
		s.async = true;
		s.onload = () => (window.PaystackPop ? resolve() : reject(new Error("Paystack didn't load")));
		s.onerror = () => {
			loading = undefined;
			reject(new Error("Couldn't load Paystack. Check your connection and try again."));
		};
		document.head.appendChild(s);
	});
	return loading;
}

/** Local testing only: with VITE_MOCK_PAYSTACK set to the address of server/scripts/mock_paystack.py, a small
 * stand-in window replaces Paystack's checkout, so a payment can be completed or abandoned without Paystack. */
function mockCheckout(base: string, accessCode: string, on: Callbacks) {
	const box = document.createElement("div");
	box.style.cssText = "position:fixed;inset:0;z-index:9999;background:#0008;display:grid;place-items:center;font-family:system-ui";
	box.innerHTML = `<div style="background:#fff;border-radius:16px;padding:24px;width:min(92vw,360px);box-shadow:0 10px 40px #0006"><b style="font-size:18px">Test checkout</b><p style="margin:8px 0 16px;font-size:14px;color:#555">A stand-in for Paystack. No money moves.</p><div style="display:flex;gap:8px;flex-wrap:wrap"><button data-r="success" style="padding:8px 14px;border-radius:999px;background:#1c7a3c;color:#fff;border:0">Pay</button><button data-r="failed" style="padding:8px 14px;border-radius:999px;background:#a33;color:#fff;border:0">Card declined</button><button data-r="cancel" style="padding:8px 14px;border-radius:999px;border:1px solid #ccc;background:#fff">Close</button></div></div>`;
	box.onclick = async (e) => {
		const r = (e.target as HTMLElement).dataset.r;
		if (!r) return;
		box.remove();
		if (r === "cancel") return on.onCancel?.();
		await fetch(`${base}/_pay/${accessCode}?status=${r}`, { method: "POST", mode: "no-cors" });
		on.onSuccess?.({});
	};
	document.body.appendChild(box);
}

/** Opens the checkout for a payment the server started. */
export async function openCheckout(accessCode: string, on: Callbacks): Promise<void> {
	const mock = import.meta.env.VITE_MOCK_PAYSTACK as string | undefined;
	if (mock) return mockCheckout(mock, accessCode, on);
	await loadPaystack();
	new window.PaystackPop!().resumeTransaction(accessCode, on);
}
