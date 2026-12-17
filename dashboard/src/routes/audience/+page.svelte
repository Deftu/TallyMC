<script lang="ts">
	import { api, type Breakdown } from '#lib/api.ts';
	import ChartCard from '#lib/components/ChartCard.svelte';
	import RangePicker from '#lib/components/RangePicker.svelte';
	import ShareList from '#lib/components/ShareList.svelte';
	import { compareVersions, dimensionLabel, percent } from '#lib/format.ts';
	import { resource } from '#lib/resource.svelte.ts';
	import { scope } from '#lib/scope.svelte.ts';

	const LOW_SHARE = 0.02;

	const versions = resource(() => api.breakdown({ days: scope.days }, 'game_version'));
	const loaders = resource(() => api.breakdown({ days: scope.days }, 'loader'));
	const sources = resource(() => api.breakdown({ days: scope.days }, 'source'));
	const countries = resource(() => api.breakdown({ days: scope.days }, 'country'));
	const reasons = resource(() => api.breakdown({ days: scope.days }, 'reason'));
	const dependents = resource(() => api.breakdown({ days: scope.days }, 'dependent'));

	const versionRows = $derived([...(versions.data?.rows ?? [])].filter((r) => r.downloads > 0).sort((a, b) => compareVersions(a.value, b.value)));

	/** Versions that together get under 5% of downloads, oldest first: the cheapest targets to stop building. */
	const dropCandidates = $derived.by(() => {
		const total = versions.data?.total ?? 0;
		if (total <= 0) return [];
		return versionRows.filter((r) => r.downloads / total < LOW_SHARE).map((r) => r.value);
	});
	const dropShare = $derived.by(() => {
		const total = versions.data?.total ?? 0;
		const rows = versions.data?.rows ?? [];
		return total > 0 ? rows.filter((r) => dropCandidates.includes(r.value)).reduce((a, r) => a + r.downloads, 0) / total : 0;
	});

	const empty = (d: Breakdown | undefined, text: string) => (d && d.rows.length === 0 && d.unknown === 0 ? text : null);
</script>

<svelte:head><title>Audience · TallyMC</title></svelte:head>

<div class="tl-page-head">
	<div>
		<h1 class="dfg-heading-2">Audience</h1>
		<p class="dfg-body-sm dfg-text-muted" style="margin: 4px 0 0">What your players run, and where they find your projects</p>
	</div>
	<div class="tl-filters"><RangePicker /></div>
</div>

{#if dropCandidates.length > 0}
	<div class="dfg-alert dfg-alert-info">
		<div class="dfg-alert-title">
			{dropCandidates.length === 1 ? '1 Minecraft version gets' : `${dropCandidates.length} Minecraft versions each get`} under {percent(LOW_SHARE)} of downloads
		</div>
		<p class="dfg-body-sm" style="margin: 0">
			{dropCandidates.join(', ')}. Together they're {percent(dropShare)} of the downloads that named a version, so they're the cheapest ones to stop building.
		</p>
	</div>
{/if}

<div class="tl-grid-2">
	<ChartCard title="Minecraft versions" subtitle="Newest first" loading={versions.loading} empty={empty(versions.data, 'No version data yet.')}>
		<ShareList rows={versionRows} total={versions.data?.total ?? 0} label={(v) => dimensionLabel('game_version', v)} lowShare={LOW_SHARE} limit={16} unknown={versions.data?.unknown} unknownText="didn't name a Minecraft version" />
	</ChartCard>

	<div style="display: grid; gap: var(--dfg-space-3)">
		<ChartCard title="Loaders" loading={loaders.loading} empty={empty(loaders.data, 'No loader data yet.')}>
			<ShareList rows={loaders.data?.rows ?? []} total={loaders.data?.total ?? 0} label={(v) => dimensionLabel('loader', v)} unknown={loaders.data?.unknown} unknownText="didn't name a loader" />
		</ChartCard>

		<ChartCard title="Where downloads come from" subtitle="Modrinth only" loading={sources.loading} empty={empty(sources.data, 'No source data yet.')}>
			<ShareList rows={sources.data?.rows ?? []} total={sources.data?.total ?? 0} label={(v) => dimensionLabel('source', v)} limit={8} unknown={sources.data?.unknown} unknownText="didn't say where they came from" />
		</ChartCard>
	</div>

	<ChartCard
		title="Countries"
		subtitle="Modrinth only"
		loading={countries.loading}
		empty={empty(countries.data, 'No country data yet.')}
	>
		<ShareList rows={countries.data?.rows ?? []} total={countries.data?.total ?? 0} label={(v) => dimensionLabel('country', v)} limit={10} unknown={countries.data?.unknown} unknownText="had no country, or Modrinth hid it" />
	</ChartCard>

	<div style="display: grid; gap: var(--dfg-space-3); align-content: start">
		<ChartCard title="Why people download" subtitle="Modrinth only" loading={reasons.loading} empty={empty(reasons.data, 'No download reasons yet.')}>
			<ShareList rows={reasons.data?.rows ?? []} total={reasons.data?.total ?? 0} label={(v) => dimensionLabel('reason', v)} unknown={reasons.data?.unknown} unknownText="had no reason recorded" />
		</ChartCard>

		<ChartCard
			title="Installed as a dependency of"
			subtitle="Modrinth only. The projects that brought yours along."
			loading={dependents.loading}
			empty={empty(dependents.data, 'Nothing has pulled your projects in as a dependency yet.')}
		>
			<ShareList rows={dependents.data?.rows ?? []} total={dependents.data?.total ?? 0} label={(v) => v} limit={10}>
				{#snippet detail(r)}
					Pulled in
					{#each r.targets ?? [] as t, i (t.key)}{i > 0 ? ', ' : ' '}<a href="/projects/{t.key}">{t.name}</a>{/each}
				{/snippet}
			</ShareList>
		</ChartCard>
	</div>
</div>

{#if versions.error || loaders.error || sources.error || countries.error || reasons.error || dependents.error}
	<div class="dfg-alert dfg-alert-error" role="alert">
		{versions.error ?? loaders.error ?? sources.error ?? countries.error ?? reasons.error ?? dependents.error}
	</div>
{/if}
