import { useState } from "react";
import { download, qs } from "@/api/client";
import { todayISO } from "@/ui/format";
import { useTitle } from "@/ui/hooks";
import { Icon } from "@/ui/icons";
import { Card, PageHeader } from "@/ui/kit";
import { fail, toast } from "@/ui/toast";

const FILES = [
	{ file: "orders.csv", title: "Orders", text: "Every order with its customer, books, money, agent and dates. Filter by dates below.", dates: true },
	{ file: "agents.csv", title: "Agents", text: "Each agent’s books held, open and delivered orders, delivery pay and open stock differences." },
	{ file: "stock-ledger.csv", title: "Stock ledger", text: "Every movement of books, including voided lines and who recorded them.", dates: true },
	{ file: "variances.csv", title: "Stock differences", text: "Every stock check: what the agent said, what the ledger said, and how it was settled." },
	{ file: "affiliates.csv", title: "Affiliates", text: "Each affiliate with their orders, revenue and earnings to date." },
	{ file: "payments.csv", title: "Payments", text: "Every payment an agent made or the office recorded: who, how much, how and when. Filter by dates below.", dates: true },
	{ file: "payment-orders.csv", title: "Orders turned in", text: "Every order whose money has been turned in, with the payment it was in. Filter by dates below.", dates: true },
	{ file: "earnings.csv", title: "Earnings by month", text: "Delivered orders by month and affiliate: what each is owed." },
];

export default function Exports() {
	useTitle("Exports");
	const [from, setFrom] = useState("");
	const [to, setTo] = useState("");
	const [busy, setBusy] = useState("");
	const get = async (file: string, dates?: boolean) => {
		setBusy(file);
		try { await download(`/api/exports/${file}${dates ? qs({ from, to }) : ""}`, `${file.replace(".csv", "")}-${todayISO()}.csv`); toast.success("Download started"); } catch (e) { fail(e); } finally { setBusy(""); }
	};
	return (
		<>
			<PageHeader title="Exports">Records as spreadsheets (CSV, opens in Excel). Each download is written to the activity log.</PageHeader>
			<div className="flex flex-wrap items-end gap-3">
				<label className="text-xs font-medium">From<input type="date" className="input input-sm mt-1 block w-40" value={from} onChange={(e) => setFrom(e.target.value)} /></label>
				<label className="text-xs font-medium">To<input type="date" className="input input-sm mt-1 block w-40" value={to} onChange={(e) => setTo(e.target.value)} /></label>
				<p className="pb-2 text-xs text-base-content/60">Dates apply to orders, payments and the stock ledger.</p>
			</div>
			<div className="grid gap-5 md:grid-cols-2">
				{FILES.map((f) => (
					<Card key={f.file} title={f.title} subtitle={f.text}>
						<button className="btn btn-sm" disabled={busy === f.file} onClick={() => void get(f.file, f.dates)}>{busy === f.file ? <span className="loading loading-spinner loading-xs" /> : <Icon name="download" className="size-4" />} Download CSV</button>
					</Card>
				))}
			</div>
		</>
	);
}
