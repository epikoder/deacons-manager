import { useState } from "react";
import { Card } from "@/ui/kit";
import { toast } from "@/ui/toast";

export interface GuideFile { path: string; code: string }
export interface Guide { static: GuideFile[]; php: GuideFile[] }

const copy = (text: string) => navigator.clipboard?.writeText(text).then(() => toast.success("Copied"), () => toast.error("Couldn’t copy; select the text and copy it by hand"));

const download = (name: string, text: string) => {
	const url = URL.createObjectURL(new Blob([text], { type: "text/plain;charset=utf-8" }));
	const a = document.createElement("a");
	a.href = url;
	a.download = name;
	a.click();
	URL.revokeObjectURL(url);
};

function File({ file, lines }: { file: GuideFile; lines?: number }) {
	const name = file.path.split("/").pop() ?? file.path;
	return (
		<div className="overflow-hidden rounded-box border border-base-300">
			<div className="flex flex-wrap items-center gap-2 border-b border-base-300 bg-base-200/60 px-3 py-2">
				<code className="text-sm font-semibold">{file.path}</code>
				<span className="ml-auto flex gap-1">
					<button className="btn btn-xs" onClick={() => void copy(file.code)}>Copy</button>
					<button className="btn btn-xs" onClick={() => download(name, file.code)}>Download</button>
				</span>
			</div>
			<pre className="max-h-64 overflow-auto bg-base-200/30 p-3 text-xs" style={lines ? { maxHeight: `${lines * 1.25}rem` } : undefined}>{file.code}</pre>
		</div>
	);
}

const TABS = [["static", "Static site"], ["php", "cPanel (PHP)"]] as const;

/** How to put a store on an affiliate's own hosting. Only for addresses that aren't served from here. */
export function DeploymentGuide({ guide }: { guide: Guide }) {
	const [tab, setTab] = useState<(typeof TABS)[number][0]>("static");
	return (
		<Card title="Deployment guide" subtitle="Only for an address on the affiliate’s own hosting. A domain served from here needs none of this: its home page and /thank-you both work by themselves.">
			<div role="tablist" className="tabs tabs-box w-fit max-w-full">
				{TABS.map(([k, l]) => <button key={k} role="tab" className={`tab ${tab === k ? "tab-active" : ""}`} onClick={() => setTab(k)}>{l}</button>)}
			</div>
			{tab === "static" ? (
				<div className="mt-4 flex flex-col gap-4">
					<ol className="list-decimal space-y-1 pl-5 text-sm text-base-content/80">
						<li>Make these two files and upload them to the site’s main folder. The second goes in a folder named <code>thank-you</code>.</li>
						<li>The home page shows the store, and <code>/thank-you</code> shows the thank-you page. Both load the store from here, so a theme or price change needs <b>no new upload</b>: just press Publish.</li>
						<li>The Meta Pixel counts the page view and the lead for you; nothing else to add.</li>
						<li>The files also carry the icon, title, description and picture shown when the link is shared on WhatsApp or Facebook. They are written into the file, so if the store’s name or tagline changes, upload the files again (the cPanel version updates by itself).</li>
					</ol>
					{guide.static.map((f) => <File key={f.path} file={f} lines={14} />)}
					<p className="text-xs text-base-content/60">Already have a page? Put only the snippet from <code>index.html</code> (the <code>&lt;div&gt;</code> and the <code>&lt;script&gt;</code>) where the store should appear, and the same snippet on the <code>/thank-you</code> page.</p>
				</div>
			) : (
				<div className="mt-4 flex flex-col gap-4">
					<ol className="list-decimal space-y-1 pl-5 text-sm text-base-content/80">
						<li>In cPanel’s File Manager open the site’s main folder (<code>public_html</code>) and replace <code>index.php</code> with the file below. Make a folder named <code>thank-you</code> and put the second file in it as <code>index.php</code>.</li>
						<li>The first visit downloads the store’s files into a <code>p50-store</code> folder beside it, and every visitor is served from your own hosting after that. Needs PHP 7.4 or newer, and the folder must be writable (it is, on cPanel).</li>
						<li>Every couple of minutes the file reads a tiny <b>hash</b> file published with the store. When it changes (a theme update, new prices, a new version of the store), the files are downloaded again by themselves. Nothing to upload twice.</li>
						<li>If a download fails, the last saved copy keeps working. If there never was one, the store loads from where it is published, like the pasted snippet.</li>
					</ol>
					{guide.php.map((f, i) => <File key={f.path} file={f} lines={i === 0 ? 18 : 6} />)}
					<p className="text-xs text-base-content/60">If the home page is a different file (for example <code>index.html</code> comes first), delete or rename that one so <code>index.php</code> is used. After pressing <b>Publish</b> for the first time since this feature arrived, the hash file exists and the download starts working.</p>
				</div>
			)}
		</Card>
	);
}
