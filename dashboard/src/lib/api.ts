export type Platform = 'modrinth' | 'curseforge';
/** Platforms plus the places supporters pay through. */
export type MoneySource = Platform | 'kofi' | 'github';

export interface Stat {
	value: number;
	previous: number;
	trend: number[];
}

export interface Overview {
	start: string;
	end: string;
	downloads: Stat;
	views: Stat;
	revenue: Stat;
	revenue_partial: boolean;
	support: Stat | null;
	followers_gained: number;
	month_to_date: number;
	month_projection: number;
	lifetime: number;
	balances: { platform: MoneySource; balance_usd: number; taken_at: string }[];
	sources: { source: string; ok: boolean; finished_at: string; message: string | null }[];
	has_data: boolean;
}

export interface Series {
	key: string;
	label: string;
	values: number[];
}

export interface Timeseries {
	days: string[];
	series: Series[];
}

export interface ProjectRow {
	key: string;
	name: string;
	icon_url: string | null;
	platforms: { platform: Platform; url: string }[];
	downloads: number;
	downloads_previous: number;
	views: number;
	revenue: number;
	modrinth_downloads: number;
	total_downloads: number;
	followers: number;
	trend: number[];
	last_release: string | null;
}

export interface BreakdownRow {
	value: string;
	downloads: number;
	previous: number;
	modrinth: number;
	curseforge: number;
	/** For dependents: which of your projects this one pulled in. */
	targets?: { key: string; name: string; downloads: number }[];
}

export interface Breakdown {
	rows: BreakdownRow[];
	/** Downloads that reported a value. Shares are out of this. */
	total: number;
	/** Downloads that reported no value. */
	unknown: number;
	platforms: Platform[];
}

export interface ReleaseImpact {
	key: string;
	project: string;
	day: string;
	versions: string[];
	platforms: Platform[];
	game_versions: string[];
	before: number;
	after: number | null;
}

export interface SupportEntry {
	source: 'kofi' | 'github';
	received_at: string;
	amount: number;
	currency: string;
	kind: string;
	recurring: boolean;
	supporter: string | null;
	message: string | null;
	tier: string | null;
}

export interface Support {
	recent: SupportEntry[];
	monthly_supporters: number;
	monthly_usd: number;
}

export interface Weekday {
	weekday: number;
	average: number;
}

export class ApiError extends Error {
	constructor(
		message: string,
		readonly status: number
	) {
		super(message);
	}
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
	let res: Response;
	try {
		res = await fetch(`/api${path}`, {
			...init,
			headers: { 'Content-Type': 'application/json', ...init?.headers },
			credentials: 'same-origin'
		});
	} catch {
		throw new ApiError("Couldn't reach TallyMC. Check that the server is running.", 0);
	}
	if (res.status === 204 || res.status === 202) return undefined as T;
	const body = await res.json().catch(() => null);
	if (!res.ok) {
		if (res.status === 401) onUnauthorized?.();
		throw new ApiError(body?.error ?? `The server answered ${res.status}.`, res.status);
	}
	return body as T;
}

let onUnauthorized: (() => void) | undefined;

export function handleUnauthorized(fn: () => void) {
	onUnauthorized = fn;
}

function query(params: Record<string, string | number | undefined | null>) {
	const q = new URLSearchParams();
	for (const [k, v] of Object.entries(params)) if (v !== undefined && v !== null && v !== '') q.set(k, String(v));
	return q.toString();
}

export interface Scope {
	days: number;
	group?: string;
}

export type Dimension = 'game_version' | 'loader' | 'source' | 'country' | 'reason' | 'dependent';

export const api = {
	session: () => request<{ signed_in: boolean; auth_required: boolean }>('/session'),
	login: (password: string) => request<void>('/login', { method: 'POST', body: JSON.stringify({ password }) }),
	logout: () => request<void>('/logout', { method: 'POST' }),
	collect: () => request<void>('/collect', { method: 'POST' }),
	overview: (s: Scope) => request<Overview>(`/overview?${query({ ...s })}`),
	timeseries: (s: Scope, metric: 'downloads' | 'views' | 'revenue', by?: 'platform' | 'project') =>
		request<Timeseries>(`/timeseries?${query({ ...s, metric, by })}`),
	projects: (s: Scope) => request<ProjectRow[]>(`/projects?${query({ ...s })}`),
	breakdown: (s: Scope, dimension: Dimension) =>
		request<Breakdown>(`/breakdown?${query({ ...s, dimension })}`),
	releases: (s: Scope) => request<ReleaseImpact[]>(`/releases?${query({ ...s })}`),
	weekdays: (s: Scope) => request<Weekday[]>(`/weekdays?${query({ ...s })}`),
	support: () => request<Support>('/support')
};
