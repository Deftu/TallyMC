<script lang="ts">
	import { niceTicks, type ChartSeries, type Grain } from '#lib/chart.ts';
	import { axisNumber, count, day, money } from '#lib/format.ts';

	interface Props {
		days: string[];
		series: ChartSeries[];
		isMoney?: boolean;
		grain?: Grain;
		height?: number;
		label: string;
	}

	let { days, series, isMoney = false, grain = 'day', height = 240, label }: Props = $props();

	let width = $state(0);
	let hover = $state<number | null>(null);

	const pad = { top: 12, right: 16, bottom: 28, left: 52 };
	const plotW = $derived(Math.max(0, width - pad.left - pad.right));
	const plotH = $derived(height - pad.top - pad.bottom);
	const max = $derived(Math.max(0, ...series.flatMap((s) => s.values)));
	const ticks = $derived(niceTicks(max));
	const top = $derived(ticks[ticks.length - 1] || 1);

	const x = (i: number) => pad.left + (days.length <= 1 ? plotW / 2 : (i / (days.length - 1)) * plotW);
	const y = (v: number) => pad.top + plotH - (v / top) * plotH;

	function path(values: number[]) {
		return values.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('');
	}

	const xLabels = $derived.by(() => {
		const n = days.length;
		if (!n) return [];
		const want = Math.max(2, Math.min(6, Math.floor(plotW / 90)));
		const step = Math.max(1, Math.round((n - 1) / (want - 1)));
		const out: number[] = [];
		for (let i = 0; i < n; i += step) out.push(i);
		if (n - 1 - out[out.length - 1] > step / 2) out.push(n - 1);
		else out[out.length - 1] = n - 1;
		return out;
	});

	const dateOpts = $derived<Intl.DateTimeFormatOptions>(
		grain === 'month' ? { month: 'short', year: '2-digit' } : { month: 'short', day: 'numeric' }
	);

	function move(e: PointerEvent) {
		const rect = (e.currentTarget as SVGElement).getBoundingClientRect();
		const px = e.clientX - rect.left - pad.left;
		const i = days.length <= 1 ? 0 : Math.round((px / plotW) * (days.length - 1));
		hover = Math.max(0, Math.min(days.length - 1, i));
	}

	function key(e: KeyboardEvent) {
		if (e.key === 'ArrowRight') hover = Math.min(days.length - 1, (hover ?? -1) + 1);
		else if (e.key === 'ArrowLeft') hover = Math.max(0, (hover ?? days.length) - 1);
		else return;
		e.preventDefault();
	}

	const fmt = (v: number) => (isMoney ? money(v) : count(Math.round(v)));
	const bucketLabel = (iso: string) =>
		grain === 'week' ? `Week of ${day(iso)}` : grain === 'month' ? day(iso, { month: 'long', year: 'numeric' }) : day(iso, { weekday: 'short', month: 'short', day: 'numeric' });
</script>

<div class="tl-chart" bind:clientWidth={width} style:height="{height}px">
	{#if width > 0}
		<!-- Arrow keys step through the points, so the chart takes focus. -->
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<svg
			{width}
			{height}
			role="img"
			aria-label={label}
			tabindex="0"
			onpointermove={move}
			onpointerleave={() => (hover = null)}
			onkeydown={key}
			onblur={() => (hover = null)}
		>
			{#each ticks as t (t)}
				<line class="tl-grid" x1={pad.left} x2={pad.left + plotW} y1={y(t)} y2={y(t)} />
				<text class="tl-axis" x={pad.left - 8} y={y(t)} dy="0.32em" text-anchor="end">{axisNumber(t, isMoney)}</text>
			{/each}
			{#each xLabels as i (i)}
				<text class="tl-axis" x={x(i)} y={height - 8} text-anchor={i === 0 ? 'start' : i === days.length - 1 ? 'end' : 'middle'}>
					{day(days[i], dateOpts)}
				</text>
			{/each}

			{#if hover !== null}
				<line class="tl-crosshair" x1={x(hover)} x2={x(hover)} y1={pad.top} y2={pad.top + plotH} />
			{/if}

			{#each series as s (s.key)}
				<path d={path(s.values)} fill="none" stroke={s.color} stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />
				{#if hover !== null}
					<circle class="tl-dot" cx={x(hover)} cy={y(s.values[hover] ?? 0)} r="4" fill={s.color} />
				{/if}
			{/each}
		</svg>

		{#if hover !== null}
			<div class="tl-tooltip dfg-tooltip" style:left="{x(hover)}px" class:tl-tooltip-left={x(hover) > width * 0.6} role="status">
				<div class="tl-tooltip-title">{bucketLabel(days[hover])}</div>
				{#each series as s (s.key)}
					<div class="tl-tooltip-row">
						<span class="tl-key-line" style:background={s.color}></span>
						<strong>{fmt(s.values[hover] ?? 0)}</strong>
						<span>{s.label}</span>
					</div>
				{/each}
			</div>
		{/if}
	{/if}
</div>
