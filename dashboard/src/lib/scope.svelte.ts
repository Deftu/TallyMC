const KEY = 'tallymc.days';

function initialDays(): number {
	try {
		const saved = Number(localStorage.getItem(KEY));
		if ([7, 30, 90, 365].includes(saved)) return saved;
	} catch {
		// Storage can be blocked; the default is fine.
	}
	return 30;
}

/** The date range every page is scoped to. Remembered per browser. */
export const scope = $state({ days: initialDays() });

export function setDays(days: number) {
	scope.days = days;
	try {
		localStorage.setItem(KEY, String(days));
	} catch {
		// Not worth surfacing.
	}
}

export const rangeOptions = [
	{ value: 7, label: '7 days' },
	{ value: 30, label: '30 days' },
	{ value: 90, label: '90 days' },
	{ value: 365, label: '1 year' }
];

export function againstLabel(days: number): string {
	return days === 365 ? 'the year before' : `the ${days} days before`;
}
