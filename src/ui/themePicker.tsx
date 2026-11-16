import { ThemeFrame, type SiteSnapshot, type Theme } from "./themeFrame";

/** Choose a design for a store: each is drawn with the store's own details. */
export function ThemePicker({ themes, value, onChange, site, disabled }: { themes: Theme[]; value: number | null; onChange: (id: number) => void; site?: SiteSnapshot; disabled?: boolean }) {
	const current = value ?? themes.find((t) => t.is_default)?.id;
	return (
		<div className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3" role="radiogroup" aria-label="Theme">
			{themes.map((t) => {
				const on = t.id === current;
				return (
					<button key={t.id} type="button" role="radio" aria-checked={on} disabled={disabled} onClick={() => onChange(t.id)} className={`rounded-box border-2 p-2 text-left transition ${on ? "border-primary bg-accent" : "border-base-300 hover:border-base-content/30"} disabled:opacity-60`}>
						<ThemeFrame site={site} theme={t} thumb height={190} />
						<div className="flex items-center justify-between gap-2 px-1 pb-1 pt-2">
							<span className="text-sm font-semibold">{t.name}</span>
							{on ? <span className="badge badge-sm badge-info no-shape">Chosen</span> : t.is_default ? <span className="badge badge-sm badge-ghost no-shape">Default</span> : null}
						</div>
						{t.description && <p className="line-clamp-2 px-1 pb-1 text-xs text-base-content/60">{t.description}</p>}
					</button>
				);
			})}
		</div>
	);
}
