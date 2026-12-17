<script lang="ts">
	import { niceTicks, type ChartSeries, type Grain } from '#lib/chart.ts';
	import { axisNumber, count, day, money } from '#lib/format.ts';

	interface Props {
		/** Category labels. Dates when `dates` is true. */
		days: string[];
		series: ChartSeries[];
		isMoney?: boolean;
		grain?: Grain;
		dates?: boolean;
		height?: number;
		label: string;
	}

	let { days, series, isMoney = false, grain = 'day', dates = true, height = 240, label }: Props = $props();

	let width = $state(0);
	let hover = $state<number | null>(null);

	const pad = { top: 12, right: 8, bottom: 28, left: 52 };
	const plotW = $derived(Math.max(0, width - pad.left - pad.right));
	const plotH = $derived(height - pad.top - pad.bottom);
	const totals = $derived(days.map((_, i) => series.reduce((a, s) => a + (s.values[i] ?? 0), 0)));
	const ticks = $derived(niceTicks(Math.max(0, ...totals)));
	const top = $derived(ticks[ticks.length - 1] || 1);
	const slot = $derived(days.length ? plotW / days.length : 0);
	const barW = $derived(Math.max(1, Math.min(24, slot - 2)));
	const GAP = 2;

	const y = (v: number) => pad.top + plotH - (v / top) * plotH;
	const cx = (i: number) => pad.left + slot * i + slot / 2;

	/** Segments of one column, bottom up, with a surface gap between them and a rounded top. */
	function segments(i: number) {
		const out: { key: string; color: string; y: number; h: number; top: boolean }[] = [];
		let acc = 0;
		const visible = series.filter((s) => (s.values[i] ?? 0) > 0);
		visible.forEach((s, n) => {
			const v = s.values[i];
			const y0 = y(acc);
			const y1 = y(acc + v);
			acc += v;
			const gap = n > 0 ? GAP : 0;
			out.push({ key: s.key, color: s.color, y: y1, h: Math.max(0, y0 - y1 - gap), top: n === visible.length - 1 });
		});
		return out;
	}

	function shape(x: number, yTop: number, w: number, h: number, round: boolean) {
		const r = round ? Math.min(4, w / 2, h) : 0;
		const b = yTop + h;
		return `M${x},${b}V${yTop + r}Q${x},${yTop} ${x + r},${yTop}H${x + w - r}Q${x + w},${yTop} ${x + w},${yTop + r}V${b}Z`;
	}

	const xLabels = $derived.by(() => {
		const n = days.length;
		if (!n) return [];
		if (!dates) return days.map((_, i) => i);
		const want = Math.max(2, Math.min(6, Math.floor(plotW / 90)));
		const step = Math.max(1, Math.ceil(n / want));
		const out: number[] = [];
		for (let i = 0; i < n; i += step) out.push(i);
		return out;
	});

	const fmt = (v: number) => (isMoney ? money(v) : count(Math.round(v)));
	const title = (i: number) =>
		!dates
			? days[i]
			: grain === 'week'
				? `Week of ${day(days[i])}`
				: grain === 'month'
					? day(days[i], { month: 'long', year: 'numeric' })
					: day(days[i], { weekday: 'short', month: 'short', day: 'numeric' });
	const tick = (i: number) => (!dates ? days[i] : day(days[i], grain === 'month' ? { month: 'short', year: '2-digit' } : { month: 'short', day: 'numeric' }));

	function key(e: KeyboardEvent) {
		if (e.key === 'ArrowRight') hover = Math.min(days.length - 1, (hover ?? -1) + 1);
		else if (e.key === 'ArrowLeft') hover = Math.max(0, (hover ?? days.length) - 1);
		else return;
		e.preventDefault();
	}
</script>

<div class="tl-chart" bind:clientWidth={width} style:height="{height}px">
	{#if width > 0}
		<!-- Arrow keys step through the columns, so the chart takes focus. -->
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<svg {width} {height} role="img" aria-label={label} tabindex="0" onkeydown={key} onblur={() => (hover = null)} onpointerleave={() => (hover = null)}>
			{#each ticks as t (t)}
				<line class="tl-grid" x1={pad.left} x2={pad.left + plotW} y1={y(t)} y2={y(t)} />
				<text class="tl-axis" x={pad.left - 8} y={y(t)} dy="0.32em" text-anchor="end">{axisNumber(t, isMoney)}</text>
			{/each}
			{#each xLabels as i (i)}
				<text class="tl-axis" x={cx(i)} y={height - 8} text-anchor="middle">{tick(i)}</text>
			{/each}

			{#each days as _, i (i)}
				<g class="tl-column" class:tl-column-active={hover === i}>
					{#each segments(i) as seg (seg.key)}
						<path d={shape(cx(i) - barW / 2, seg.y, barW, seg.h, seg.top)} fill={seg.color} />
					{/each}
					<!-- The whole slot is the hit target, not just the painted bar. -->
					<rect
						role="presentation"
						x={pad.left + slot * i}
						y={pad.top}
						width={slot}
						height={plotH}
						fill="transparent"
						onpointerenter={() => (hover = i)}
					/>
				</g>
			{/each}
		</svg>

		{#if hover !== null}
			<div class="tl-tooltip dfg-tooltip" style:left="{cx(hover)}px" class:tl-tooltip-left={cx(hover) > width * 0.6} role="status">
				<div class="tl-tooltip-title">{title(hover)}</div>
				{#each series as s (s.key)}
					<div class="tl-tooltip-row">
						<span class="tl-key-line" style:background={s.color}></span>
						<strong>{fmt(s.values[hover] ?? 0)}</strong>
						<span>{s.label}</span>
					</div>
				{/each}
				{#if series.length > 1}
					<div class="tl-tooltip-row tl-tooltip-total"><strong>{fmt(totals[hover])}</strong><span>Total</span></div>
				{/if}
			</div>
		{/if}
	{/if}
</div>
