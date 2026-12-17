const compact = new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 });
const whole = new Intl.NumberFormat('en', { maximumFractionDigits: 0 });
const usd = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD' });
const usdCompact = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', notation: 'compact', maximumFractionDigits: 1 });

/** Full under 10,000, compact above it. */
export function count(n: number): string {
	return Math.abs(n) < 10_000 ? whole.format(n) : compact.format(n);
}

export function money(n: number): string {
	return Math.abs(n) < 10_000 ? usd.format(n) : usdCompact.format(n);
}

export function axisNumber(n: number, isMoney = false): string {
	if (isMoney) return Math.abs(n) < 1000 ? usd.format(n).replace(/\.00$/, '') : usdCompact.format(n);
	return Math.abs(n) < 10_000 ? whole.format(n) : compact.format(n);
}

/** Change from `previous` to `value` as a fraction, or null when there's nothing to compare with. */
export function change(value: number, previous: number): number | null {
	if (previous <= 0) return null;
	return (value - previous) / previous;
}

export function percent(fraction: number, signed = false): string {
	const digits = Math.abs(fraction) < 0.1 ? 1 : 0;
	const text = `${(Math.abs(fraction) * 100).toFixed(digits).replace(/\.0$/, '')}%`;
	if (!signed) return text;
	return fraction > 0 ? `+${text}` : fraction < 0 ? `−${text}` : text;
}

export function day(iso: string, opts: Intl.DateTimeFormatOptions = { month: 'short', day: 'numeric' }): string {
	return new Date(`${iso.slice(0, 10)}T00:00:00Z`).toLocaleDateString('en', { ...opts, timeZone: 'UTC' });
}

export function relative(iso: string): string {
	const seconds = (Date.now() - new Date(iso).getTime()) / 1000;
	const rtf = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
	if (seconds < 60) return 'just now';
	if (seconds < 3600) return rtf.format(-Math.round(seconds / 60), 'minute');
	if (seconds < 86_400) return rtf.format(-Math.round(seconds / 3600), 'hour');
	return rtf.format(-Math.round(seconds / 86_400), 'day');
}

export const platformName: Record<string, string> = {
	modrinth: 'Modrinth',
	curseforge: 'CurseForge',
	kofi: 'Ko-fi',
	github: 'GitHub Sponsors'
};

/** Platforms keep the same chart colour everywhere. */
export const platformColor: Record<string, string> = {
	modrinth: 'var(--dfg-chart-1)',
	curseforge: 'var(--dfg-chart-2)',
	kofi: 'var(--dfg-chart-3)',
	github: 'var(--dfg-chart-4)'
};

const paymentKinds: Record<string, string> = {
	donation: 'One-off',
	subscription: 'Membership',
	shop_order: 'Shop order',
	commission: 'Commission',
	one_time: 'One-off',
	monthly: 'Monthly',
	refund: 'Refund'
};

export function paymentKind(kind: string): string {
	return paymentKinds[kind] ?? kind.replace(/_/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
}

/** Dollars get the usual format; anything else shows its currency code. */
export function payment(amount: number, currency: string): string {
	if (currency === 'USD') return usd.format(amount);
	try {
		return new Intl.NumberFormat('en', { style: 'currency', currency }).format(amount);
	} catch {
		return `${amount.toFixed(2)} ${currency}`;
	}
}

export function seriesColor(key: string, index: number): string {
	return platformColor[key] ?? `var(--dfg-chart-${Math.min(index, 7) + 1})`;
}

const sourceNames: Record<string, string> = {
	website: 'Modrinth website',
	modrinth_app: 'Modrinth App',
	modrinth_hosting: 'Modrinth Hosting',
	modrinth_maven: 'Modrinth Maven',
	other: 'Other',
	unknown: 'Unknown'
};

const loaderNames: Record<string, string> = {
	fabric: 'Fabric',
	forge: 'Forge',
	neoforge: 'NeoForge',
	quilt: 'Quilt',
	ornithe: 'Ornithe',
	'legacy-fabric': 'Legacy Fabric',
	'legacy fabric': 'Legacy Fabric',
	babric: 'Babric',
	liteloader: 'LiteLoader',
	unknown: 'Unknown'
};

let regions: Intl.DisplayNames | undefined;

const reasonNames: Record<string, string> = {
	standalone: 'Downloaded on its own',
	dependency: 'As a dependency',
	modpack: 'In a modpack',
	update: 'Updates',
};

export function dimensionLabel(dimension: string, value: string): string {
	if (dimension === 'reason') return reasonNames[value] ?? (value === 'unknown' ? 'Not recorded' : value);
	if (dimension === 'source') return sourceNames[value] ?? value.replace(/(^|[-_ ])(\w)/g, (_, s, c) => (s ? ' ' : '') + c.toUpperCase());
	if (dimension === 'loader') return loaderNames[value.toLowerCase()] ?? value;
	if (dimension === 'country') {
		if (value === 'XX') return 'Hidden (small countries)';
		regions ??= new Intl.DisplayNames(['en'], { type: 'region' });
		try {
			return regions.of(value) ?? value;
		} catch {
			return value;
		}
	}
	return value === 'unknown' ? 'Unknown' : value;
}

/** Compares Minecraft versions newest first. Snapshots and odd names sort after releases. */
export function compareVersions(a: string, b: string): number {
	const parse = (v: string) => (/^\d+(\.\d+)*$/.test(v) ? v.split('.').map(Number) : null);
	const pa = parse(a);
	const pb = parse(b);
	if (!pa || !pb) return pa ? -1 : pb ? 1 : a.localeCompare(b);
	for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
		const d = (pb[i] ?? 0) - (pa[i] ?? 0);
		if (d) return d;
	}
	return 0;
}
