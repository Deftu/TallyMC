<script lang="ts">
	import { page } from '$app/state';
	import { api } from '#lib/api.ts';
	import { bucket, grainFor, grainLabel, type ChartSeries } from '#lib/chart.ts';
	import ChartCard from '#lib/components/ChartCard.svelte';
	import ColumnChart from '#lib/components/ColumnChart.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import LineChart from '#lib/components/LineChart.svelte';
	import RangePicker from '#lib/components/RangePicker.svelte';
	import ShareList from '#lib/components/ShareList.svelte';
	import StatTile from '#lib/components/StatTile.svelte';
	import { compareVersions, count, day, dimensionLabel, money, platformName, seriesColor } from '#lib/format.ts';
	import { resource } from '#lib/resource.svelte.ts';
	import { againstLabel, scope } from '#lib/scope.svelte.ts';

	const key = $derived(page.params.key ?? '');
	const s = $derived({ days: scope.days, group: key });

	const overview = resource(() => api.overview(s));
	const projects = resource(() => api.projects(s));
	const downloads = resource(() => api.timeseries(s, 'downloads'));
	const revenue = resource(() => api.timeseries(s, 'revenue'));
	const versions = resource(() => api.breakdown(s, 'game_version'));
	const loaders = resource(() => api.breakdown(s, 'loader'));
	const dependents = resource(() => api.breakdown(s, 'dependent'));
	const releases = resource(() => api.releases({ days: Math.max(scope.days, 90), group: key }));

	const project = $derived(projects.data?.[0]);
	const grain = $derived(grainFor(scope.days));
	const against = $derived(againstLabel(scope.days));

	function chartData(data: { days: string[]; series: { key: string; label: string; values: number[] }[] } | undefined) {
		if (!data) return { days: [], series: [] as ChartSeries[] };
		return bucket(data.days, data.series.map((x, i) => ({ ...x, color: seriesColor(x.key, i) })), grain);
	}
	const downloadsChart = $derived(chartData(downloads.data));
	const revenueChart = $derived(chartData(revenue.data));
	const versionRows = $derived([...(versions.data?.rows ?? [])].sort((a, b) => compareVersions(a.value, b.value)));
	const o = $derived(overview.data);
</script>

<svelte:head><title>{project?.name ?? 'Project'} · TallyMC</title></svelte:head>

<div class="tl-page-head">
	<div>
		<a class="dfg-button dfg-button-ghost dfg-button-sm" href="/projects" style="margin-left: -8px"><Icon name="back" size={16} />Projects</a>
		<div class="tl-project" style="margin-top: 8px">
			{#if project?.icon_url}<img class="tl-project-icon" src={project.icon_url} alt="" style="width: 44px; height: 44px" />{/if}
			<h1 class="dfg-heading-2">{project?.name ?? key}</h1>
		</div>
	</div>
	<div class="tl-filters">
		{#each project?.platforms ?? [] as pl (pl.platform)}
			<a class="dfg-button dfg-button-sm" href={pl.url} target="_blank" rel="noreferrer">{platformName[pl.platform]}<Icon name="external" size={14} /></a>
		{/each}
		<RangePicker />
	</div>
</div>

{#if projects.data && !project}
	<div class="dfg-alert dfg-alert-warning" role="alert">There's no project called “{key}”.</div>
{:else}
	{#if o}
		<div class="tl-grid-stats">
			<StatTile label="Downloads" value={count(o.downloads.value)} current={o.downloads.value} previous={o.downloads.previous} {against} trend={o.downloads.trend} />
			<StatTile label="Earned on Modrinth" value={money(o.revenue.value)} current={o.revenue.value} previous={o.revenue.previous} {against} trend={o.revenue.trend} />
			<StatTile label="Page views" value={count(o.views.value)} current={o.views.value} previous={o.views.previous} {against} note="Modrinth only" />
			<StatTile label="New followers" value={count(o.followers_gained)} note="Modrinth only" />
		</div>
	{/if}

	<ChartCard
		title="Downloads"
		subtitle="{grainLabel(grain)[0].toUpperCase()}{grainLabel(grain).slice(1)}, by platform"
		loading={downloads.loading}
		legend={downloadsChart.series.map((x) => ({ label: x.label, color: x.color, shape: 'line' as const }))}
		table={{ ...downloadsChart, grain }}
		empty={downloads.data && downloadsChart.series.length === 0 ? 'No downloads recorded in this range yet.' : null}
	>
		<LineChart {...downloadsChart} {grain} label="Downloads of {project?.name ?? key}" />
	</ChartCard>

	<ChartCard
		title="Earnings on Modrinth"
		subtitle={grainLabel(grain)[0].toUpperCase() + grainLabel(grain).slice(1)}
		loading={revenue.loading}
		table={{ ...revenueChart, isMoney: true, grain }}
		empty={revenue.data && revenueChart.series.length === 0 ? 'No Modrinth earnings for this project in this range.' : null}
	>
		<ColumnChart {...revenueChart} isMoney {grain} label="Modrinth earnings of {project?.name ?? key}" />
	</ChartCard>

	<div class="tl-grid-2">
		<ChartCard title="Minecraft versions" subtitle="Share of downloads, newest version first" loading={versions.loading} empty={versions.data && versionRows.length === 0 && versions.data.unknown === 0 ? 'No version data yet.' : null}>
			<ShareList rows={versionRows} total={versions.data?.total ?? 0} label={(v) => dimensionLabel('game_version', v)} lowShare={0.02} unknown={versions.data?.unknown} unknownText="didn't name a Minecraft version" />
		</ChartCard>
		<div style="display: grid; gap: var(--dfg-space-3); align-content: start">
			<ChartCard title="Loaders" subtitle="Share of downloads" loading={loaders.loading} empty={loaders.data && loaders.data.rows.length === 0 && loaders.data.unknown === 0 ? 'No loader data yet.' : null}>
				<ShareList rows={loaders.data?.rows ?? []} total={loaders.data?.total ?? 0} label={(v) => dimensionLabel('loader', v)} unknown={loaders.data?.unknown} unknownText="didn't name a loader" />
			</ChartCard>
			<ChartCard
				title="Installed as a dependency of"
				subtitle="Modrinth only. The projects that brought this one along."
				loading={dependents.loading}
				empty={dependents.data && dependents.data.rows.length === 0 ? 'Nothing has pulled this project in as a dependency yet.' : null}
			>
				<ShareList rows={dependents.data?.rows ?? []} total={dependents.data?.total ?? 0} label={(v) => v} limit={10} />
			</ChartCard>
		</div>
	</div>

	<section class="dfg-card tl-card tl-table-card" class:tl-loading={releases.loading}>
		<header class="tl-card-head">
			<div>
				<h2 class="dfg-heading-4">Recent releases</h2>
				<p class="dfg-body-sm dfg-text-muted">Average downloads per day in the week before and after each release day</p>
			</div>
		</header>
		<div class="tl-table-wrap">
			<table class="dfg-table">
				<thead>
					<tr><th scope="col">Day</th><th scope="col">Files</th><th scope="col" class="dfg-numeric">Week before</th><th scope="col" class="dfg-numeric">Week after</th></tr>
				</thead>
				<tbody>
					{#each releases.data ?? [] as r (r.day)}
						<tr>
							<td>{day(r.day, { month: 'short', day: 'numeric', year: 'numeric' })}</td>
							<td title={r.versions.join('\n')}>{r.versions.length === 1 ? r.versions[0] : `${r.versions.length} files`}</td>
							<td class="dfg-numeric">{count(Math.round(r.before))}</td>
							<td class="dfg-numeric">{r.after === null ? 'Too soon' : count(Math.round(r.after))}</td>
						</tr>
					{:else}
						<tr><td colspan="4" class="dfg-text-muted">No releases in this range.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>
	</section>
{/if}
