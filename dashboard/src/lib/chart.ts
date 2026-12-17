export interface ChartSeries {
	key: string;
	label: string;
	values: number[];
	color: string;
}

/** Round tick values from 0 to at least `max`. */
export function niceTicks(max: number, count = 4): number[] {
	if (!(max > 0)) return [0, 1];
	const raw = max / count;
	const magnitude = 10 ** Math.floor(Math.log10(raw));
	const step = [1, 2, 2.5, 5, 10].map((m) => m * magnitude).find((s) => s >= raw) ?? raw;
	const ticks = [];
	for (let v = 0; v < max + step * 0.999; v += step) ticks.push(Number(v.toFixed(10)));
	return ticks;
}

export type Grain = 'day' | 'week' | 'month';

export function grainFor(days: number): Grain {
	if (days > 400) return 'month';
	if (days > 100) return 'week';
	return 'day';
}

/** Sums daily values into weeks (starting Monday) or months. Labels are the first day of each bucket. */
export function bucket(days: string[], series: ChartSeries[], grain: Grain): { days: string[]; series: ChartSeries[] } {
	if (grain === 'day') return { days, series };
	const keyOf = (iso: string) => {
		if (grain === 'month') return `${iso.slice(0, 7)}-01`;
		const d = new Date(`${iso}T00:00:00Z`);
		d.setUTCDate(d.getUTCDate() - ((d.getUTCDay() + 6) % 7));
		return d.toISOString().slice(0, 10);
	};
	const labels: string[] = [];
	const index = new Map<string, number>();
	const slots = days.map((d) => {
		const k = keyOf(d);
		if (!index.has(k)) {
			index.set(k, labels.length);
			labels.push(k);
		}
		return index.get(k)!;
	});
	return {
		days: labels,
		series: series.map((s) => {
			const values = new Array(labels.length).fill(0);
			s.values.forEach((v, i) => (values[slots[i]] += v));
			return { ...s, values };
		})
	};
}

export function grainLabel(grain: Grain): string {
	return grain === 'day' ? 'per day' : grain === 'week' ? 'per week' : 'per month';
}
