<script lang="ts">
	import { api, type ProjectRow } from '#lib/api.ts';
	import RangePicker from '#lib/components/RangePicker.svelte';
	import Sparkline from '#lib/components/Sparkline.svelte';
	import { change, count, day, money, percent, platformName } from '#lib/format.ts';
	import { resource } from '#lib/resource.svelte.ts';
	import { scope } from '#lib/scope.svelte.ts';

	const projects = resource(() => api.projects({ days: scope.days }));

	type SortKey = 'name' | 'downloads' | 'change' | 'revenue' | 'rpm' | 'total' | 'followers' | 'release';
	let sortKey = $state<SortKey>('downloads');
	let descending = $state(true);

	const rpm = (p: ProjectRow) => (p.modrinth_downloads > 0 && p.revenue > 0 ? (p.revenue / p.modrinth_downloads) * 1000 : null);

	const value: Record<SortKey, (p: ProjectRow) => number | string> = {
		name: (p) => p.name.toLowerCase(),
		downloads: (p) => p.downloads,
		change: (p) => change(p.downloads, p.downloads_previous) ?? -Infinity,
		revenue: (p) => p.revenue,
		rpm: (p) => rpm(p) ?? -Infinity,
		total: (p) => p.total_downloads,
		followers: (p) => p.followers,
		release: (p) => p.last_release ?? ''
	};

	const rows = $derived.by(() => {
		const list = [...(projects.data ?? [])];
		const get = value[sortKey];
		list.sort((a, b) => {
			const x = get(a);
			const y = get(b);
			const c = x < y ? -1 : x > y ? 1 : 0;
			return descending ? -c : c;
		});
		return list;
	});

	function sortBy(key: SortKey) {
		if (sortKey === key) descending = !descending;
		else {
			sortKey = key;
			descending = key !== 'name';
		}
	}

	const columns: { key: SortKey; label: string; numeric?: boolean }[] = [
		{ key: 'name', label: 'Project' },
		{ key: 'downloads', label: 'Downloads', numeric: true },
		{ key: 'change', label: 'Change', numeric: true },
		{ key: 'revenue', label: 'Earned', numeric: true },
		{ key: 'rpm', label: 'Per 1,000', numeric: true },
		{ key: 'total', label: 'All time', numeric: true },
		{ key: 'followers', label: 'Followers', numeric: true },
		{ key: 'release', label: 'Last release' }
	];
</script>

<svelte:head><title>Projects · TallyMC</title></svelte:head>

<div class="tl-page-head">
	<h1 class="dfg-heading-2">Projects</h1>
	<div class="tl-filters"><RangePicker /></div>
</div>

{#if projects.error}
	<div class="dfg-alert dfg-alert-error" role="alert">{projects.error}</div>
{/if}

<section class="dfg-card tl-card tl-table-card" class:tl-loading={projects.loading}>
	<header class="tl-card-head">
		<p class="dfg-body-sm dfg-text-muted">
			A project on both Modrinth and CurseForge shows up once. Earnings are Modrinth only, because CurseForge doesn't split points by project.
		</p>
	</header>
	<div class="tl-table-wrap">
		<table class="dfg-table">
			<thead>
				<tr>
					{#each columns as c (c.key)}
						<th
							scope="col"
							class:dfg-numeric={c.numeric}
							aria-sort={sortKey === c.key ? (descending ? 'descending' : 'ascending') : undefined}
						>
							<button type="button" onclick={() => sortBy(c.key)}>{c.label}{sortKey === c.key ? (descending ? ' ↓' : ' ↑') : ''}</button>
						</th>
					{/each}
					<th scope="col"><span class="tl-visually-hidden">Trend</span></th>
				</tr>
			</thead>
			<tbody>
				{#each rows as p (p.key)}
					{@const delta = change(p.downloads, p.downloads_previous)}
					{@const perK = rpm(p)}
					<tr>
						<td>
							<a class="tl-project" href="/projects/{p.key}">
								{#if p.icon_url}<img class="tl-project-icon" src={p.icon_url} alt="" loading="lazy" />{:else}<span class="tl-project-icon"></span>{/if}
								<span>
									<span class="tl-project-name">{p.name}</span>
									<span class="tl-platforms">
										{#each p.platforms as pl (pl.platform)}<span class="dfg-tag">{platformName[pl.platform]}</span>{/each}
									</span>
								</span>
							</a>
						</td>
						<td class="dfg-numeric">{count(p.downloads)}</td>
						<td class="dfg-numeric" class:tl-up={delta !== null && delta > 0.005} class:tl-down={delta !== null && delta < -0.005}>
							{delta === null ? '–' : percent(delta, true)}
						</td>
						<td class="dfg-numeric">{p.revenue > 0 ? money(p.revenue) : '–'}</td>
						<td class="dfg-numeric">{perK === null ? '–' : money(perK)}</td>
						<td class="dfg-numeric">{count(p.total_downloads)}</td>
						<td class="dfg-numeric">{count(p.followers)}</td>
						<td>{p.last_release ? day(p.last_release, { month: 'short', day: 'numeric', year: 'numeric' }) : '–'}</td>
						<td><Sparkline values={p.trend} /></td>
					</tr>
				{:else}
					<tr><td colspan="9" class="dfg-text-muted">{projects.loading ? 'Loading…' : 'No projects yet. They show up after the first check.'}</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</section>
