<script lang="ts">
	import { api } from '#lib/api.ts';
	import { bucket, grainFor, grainLabel, type ChartSeries } from '#lib/chart.ts';
	import ChartCard from '#lib/components/ChartCard.svelte';
	import ColumnChart from '#lib/components/ColumnChart.svelte';
	import LineChart from '#lib/components/LineChart.svelte';
	import RangePicker from '#lib/components/RangePicker.svelte';
	import StatTile from '#lib/components/StatTile.svelte';
	import { count, day, money, payment, paymentKind, platformName, relative, seriesColor } from '#lib/format.ts';
	import { resource } from '#lib/resource.svelte.ts';
	import { againstLabel, scope } from '#lib/scope.svelte.ts';

	const overview = resource(() => api.overview({ days: scope.days }));
	const revenue = resource(() => api.timeseries({ days: scope.days }, 'revenue'));
	const downloads = resource(() => api.timeseries({ days: scope.days }, 'downloads'));
	const weekdays = resource(() => api.weekdays({ days: Math.max(scope.days, 28) }));
	const projects = resource(() => api.projects({ days: scope.days }));
	const support = resource(() => api.support());

	const grain = $derived(grainFor(scope.days));
	const against = $derived(againstLabel(scope.days));

	function chartData(data: { days: string[]; series: { key: string; label: string; values: number[] }[] } | undefined) {
		if (!data) return { days: [], series: [] as ChartSeries[] };
		const series = data.series.map((s, i) => ({ ...s, color: seriesColor(s.key, i) }));
		return bucket(data.days, series, grain);
	}

	const revenueChart = $derived(chartData(revenue.data));
	const downloadsChart = $derived(chartData(downloads.data));

	const weekdayNames = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
	const weekdayChart = $derived({
		days: weekdayNames,
		series: [{ key: 'avg', label: 'Average downloads', values: weekdays.data?.map((w) => w.average) ?? [], color: 'var(--dfg-chart-1)' }]
	});
	const busiest = $derived.by(() => {
		const w = weekdays.data;
		if (!w?.length || w.every((d) => d.average === 0)) return null;
		const best = w.reduce((a, b) => (b.average > a.average ? b : a));
		const mean = w.reduce((a, b) => a + b.average, 0) / w.length;
		return { name: ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'][best.weekday], lift: mean > 0 ? best.average / mean - 1 : 0 };
	});

	const o = $derived(overview.data);
	const perThousand = $derived(o && o.downloads.value > 0 ? (o.revenue.value / o.downloads.value) * 1000 : null);
	const perThousandPrev = $derived(o && o.downloads.previous > 0 ? (o.revenue.previous / o.downloads.previous) * 1000 : undefined);
	const waiting = $derived(o?.balances.reduce((a, b) => a + b.balance_usd, 0) ?? 0);
	const failing = $derived(o?.sources.filter((s) => !s.ok) ?? []);
	const lastOk = $derived(
		o?.sources
			.filter((s) => s.ok)
			.map((s) => s.finished_at)
			.sort()
			.at(-1)
	);

	const sourceNames: Record<string, string> = {
		modrinth: 'Modrinth',
		'curseforge-points': 'CurseForge points',
		'curseforge-projects': 'CurseForge projects',
		'github-sponsors': 'GitHub Sponsors'
	};
	const legend = (chart: { series: ChartSeries[] }, shape: 'line' | 'box') => chart.series.map((s) => ({ label: s.label, color: s.color, shape }));
</script>

<svelte:head><title>Overview · TallyMC</title></svelte:head>

<div class="tl-page-head">
	<div>
		<h1 class="dfg-heading-2">Overview</h1>
		{#if lastOk}<p class="dfg-body-sm dfg-text-muted" style="margin: 4px 0 0">Updated {relative(lastOk)}</p>{/if}
	</div>
	<div class="tl-filters"><RangePicker /></div>
</div>

{#each failing as s (s.source)}
	<div class="dfg-alert dfg-alert-warning" role="alert">
		<div class="dfg-alert-title">{sourceNames[s.source] ?? s.source} didn't update {relative(s.finished_at)}</div>
		<p class="dfg-body-sm" style="margin: 0">{s.message}</p>
	</div>
{/each}

{#if overview.error}
	<div class="dfg-alert dfg-alert-error" role="alert">{overview.error}</div>
{:else if o && !o.has_data}
	<div class="dfg-card dfg-empty">
		<div class="dfg-empty-title dfg-heading-4">Nothing collected yet</div>
		<p class="dfg-empty-text dfg-body-sm dfg-text-muted">
			TallyMC checks your platforms every hour. Press Check now to start, then come back in a minute. The first Modrinth check pulls in
			up to three years of history.
		</p>
	</div>
{:else if o}
	<section class="dfg-card tl-hero" class:tl-loading={overview.loading}>
		<div>
			<div class="dfg-label-sm dfg-text-muted">Earned this month</div>
			<div class="tl-hero-value">{money(o.month_to_date)}</div>
		</div>
		<dl class="tl-hero-side">
			<div>
				<dt class="dfg-label-sm dfg-text-muted">On pace for</dt>
				<dd>{money(o.month_projection)}</dd>
			</div>
			<div>
				<dt class="dfg-label-sm dfg-text-muted">Waiting to be paid out</dt>
				<dd title={o.balances.map((b) => `${platformName[b.platform]}: ${money(b.balance_usd)}`).join('\n')}>{money(waiting)}</dd>
			</div>
			<div>
				<dt class="dfg-label-sm dfg-text-muted">All time</dt>
				<dd>{money(o.lifetime)}</dd>
			</div>
		</dl>
	</section>

	<div class="tl-grid-stats">
		<StatTile label={o.support ? 'Platform earnings' : 'Earned'} value={money(o.revenue.value)} current={o.revenue.value} previous={o.revenue.previous} {against} trend={o.revenue.trend} />
		<StatTile label="Downloads" value={count(o.downloads.value)} current={o.downloads.value} previous={o.downloads.previous} {against} trend={o.downloads.trend} />
		<StatTile label="Page views" value={count(o.views.value)} current={o.views.value} previous={o.views.previous} {against} trend={o.views.trend} note="Modrinth only" />
		<StatTile
			label="Earned per 1,000 downloads"
			value={perThousand === null ? '–' : money(perThousand)}
			current={perThousand ?? undefined}
			previous={perThousandPrev}
			{against}
		/>
		<StatTile label="New followers" value={count(o.followers_gained)} note="Modrinth only" />
		{#if o.support}
			<StatTile
				label="From supporters"
				value={money(o.support.value)}
				current={o.support.value}
				previous={o.support.previous}
				{against}
				trend={o.support.trend}
				note="Ko-fi and GitHub Sponsors"
			/>
		{/if}
	</div>
{/if}

{#if o?.has_data !== false}
	<ChartCard
		title="Earnings"
		subtitle="{grainLabel(grain)[0].toUpperCase()}{grainLabel(grain).slice(1)}. Modrinth reports a day's earnings a day or two late."
		loading={revenue.loading}
		legend={legend(revenueChart, 'box')}
		table={{ ...revenueChart, isMoney: true, grain }}
		empty={revenue.data && revenueChart.series.length === 0 ? 'No earnings recorded in this range yet.' : null}
	>
		<ColumnChart {...revenueChart} isMoney {grain} label="Earnings by source, {grainLabel(grain)}" />
	</ChartCard>

	<ChartCard
		title="Downloads"
		subtitle="{grainLabel(grain)[0].toUpperCase()}{grainLabel(grain).slice(1)}, by platform"
		loading={downloads.loading}
		legend={legend(downloadsChart, 'line')}
		table={{ ...downloadsChart, grain }}
		empty={downloads.data && downloadsChart.series.length === 0 ? 'No downloads recorded in this range yet.' : null}
	>
		<LineChart {...downloadsChart} {grain} label="Downloads by platform, {grainLabel(grain)}" />
	</ChartCard>

	<div class="tl-grid-2">
		<ChartCard
			title="Busiest days"
			subtitle={busiest && busiest.lift > 0.02
				? `${busiest.name} gets ${Math.round(busiest.lift * 100)}% more downloads than an average day.`
				: 'Average downloads for each day of the week.'}
			loading={weekdays.loading}
			table={{ ...weekdayChart, dates: false }}
		>
			<ColumnChart {...weekdayChart} dates={false} height={200} label="Average downloads by day of the week" />
		</ChartCard>

		<section class="dfg-card tl-card" class:tl-loading={projects.loading}>
			<header class="tl-card-head">
				<div>
					<h2 class="dfg-heading-4">Top projects</h2>
					<p class="dfg-body-sm dfg-text-muted">By downloads in this range</p>
				</div>
				<a class="dfg-button dfg-button-ghost dfg-button-sm" href="/projects">See all</a>
			</header>
			<ul class="dfg-list" style="margin: 0; padding: 0; list-style: none">
				{#each (projects.data ?? []).slice(0, 5) as p (p.key)}
					<li class="dfg-row dfg-row-default">
						<a class="tl-project" href="/projects/{p.key}" style="flex: 1">
							{#if p.icon_url}<img class="tl-project-icon" src={p.icon_url} alt="" loading="lazy" />{:else}<span class="tl-project-icon"></span>{/if}
							<span class="tl-project-name">{p.name}</span>
						</a>
						<span class="dfg-label-base dfg-tabular">{count(p.downloads)}</span>
					</li>
				{:else}
					<li class="dfg-body-sm dfg-text-muted">No projects yet.</li>
				{/each}
			</ul>
		</section>

		{#if support.data && support.data.recent.length > 0}
			{@const sd = support.data}
			<section class="dfg-card tl-card">
				<header class="tl-card-head">
					<div>
						<h2 class="dfg-heading-4">Supporters</h2>
						<p class="dfg-body-sm dfg-text-muted">
							{sd.monthly_supporters > 0
								? `${sd.monthly_supporters} paying every month, ${money(sd.monthly_usd)} a month in total`
								: 'Latest payments from Ko-fi and GitHub Sponsors'}
						</p>
					</div>
				</header>
				<ul class="dfg-list" style="margin: 0; padding: 0; list-style: none">
					{#each sd.recent as p, i (i)}
						<li class="dfg-row dfg-row-default">
							<div class="dfg-row-text" style="flex: 1">
								<span class="dfg-row-title">{p.supporter ?? 'Private supporter'}</span>
								<span class="dfg-row-description">
									{platformName[p.source]} · {paymentKind(p.kind)}{p.tier ? ` · ${p.tier}` : ''} · {day(p.received_at)}
								</span>
								{#if p.message}<span class="dfg-body-sm tl-support-message">{p.message}</span>{/if}
							</div>
							<span class="dfg-label-base dfg-tabular" class:tl-down={p.amount < 0}>{payment(p.amount, p.currency)}</span>
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	</div>
{/if}
