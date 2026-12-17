<script lang="ts">
	import { api } from '#lib/api.ts';
	import RangePicker from '#lib/components/RangePicker.svelte';
	import { change, count, day, percent, platformName } from '#lib/format.ts';
	import { resource } from '#lib/resource.svelte.ts';
	import { scope } from '#lib/scope.svelte.ts';

	const releases = resource(() => api.releases({ days: Math.max(scope.days, 30) }));

	const measured = $derived((releases.data ?? []).filter((r) => r.after !== null && r.before > 0));
	const typical = $derived.by(() => {
		const lifts = measured.map((r) => change(r.after!, r.before)!).sort((a, b) => a - b);
		if (lifts.length < 3) return null;
		return lifts[Math.floor(lifts.length / 2)];
	});
</script>

<svelte:head><title>Releases · TallyMC</title></svelte:head>

<div class="tl-page-head">
	<div>
		<h1 class="dfg-heading-2">Releases</h1>
		<p class="dfg-body-sm dfg-text-muted" style="margin: 4px 0 0">Does shipping an update bring people in?</p>
	</div>
	<div class="tl-filters"><RangePicker /></div>
</div>

{#if typical !== null}
	<div class="dfg-alert dfg-alert-info">
		<div class="dfg-alert-title">
			{typical >= 0 ? `A typical release lifts downloads by ${percent(typical)}` : `Downloads usually dip ${percent(-typical)} after a release`}
		</div>
		<p class="dfg-body-sm" style="margin: 0">Median across {measured.length} releases in this range, comparing the week after each release with the week before.</p>
	</div>
{/if}

{#if releases.error}
	<div class="dfg-alert dfg-alert-error" role="alert">{releases.error}</div>
{/if}

<section class="dfg-card tl-card tl-table-card" class:tl-loading={releases.loading}>
	<header class="tl-card-head">
		<p class="dfg-body-sm dfg-text-muted">
			Files uploaded on the same day count as one release. Numbers are average downloads per day across every platform.
		</p>
	</header>
	<div class="tl-table-wrap">
		<table class="dfg-table">
			<thead>
				<tr>
					<th scope="col">Project</th>
					<th scope="col">Day</th>
					<th scope="col">Files</th>
					<th scope="col" class="dfg-numeric">Week before</th>
					<th scope="col" class="dfg-numeric">Week after</th>
					<th scope="col" class="dfg-numeric">Change</th>
				</tr>
			</thead>
			<tbody>
				{#each releases.data ?? [] as r (`${r.key}-${r.day}`)}
					{@const delta = r.after === null ? null : change(r.after, r.before)}
					<tr>
						<td><a class="tl-project tl-project-name" href="/projects/{r.key}">{r.project}</a></td>
						<td>{day(r.day, { month: 'short', day: 'numeric', year: 'numeric' })}</td>
						<td title={r.versions.join('\n')}>
							{r.versions.length === 1 ? r.versions[0] : `${r.versions.length} files`}
							<span class="dfg-text-muted">· {r.platforms.map((p) => platformName[p]).join(', ')}</span>
						</td>
						<td class="dfg-numeric">{count(Math.round(r.before))}</td>
						<td class="dfg-numeric">{r.after === null ? 'Too soon' : count(Math.round(r.after))}</td>
						<td class="dfg-numeric" class:tl-up={delta !== null && delta > 0.005} class:tl-down={delta !== null && delta < -0.005}>
							{delta === null ? '–' : percent(delta, true)}
						</td>
					</tr>
				{:else}
					<tr><td colspan="6" class="dfg-text-muted">{releases.loading ? 'Loading…' : 'No releases in this range.'}</td></tr>
				{/each}
			</tbody>
		</table>
	</div>
</section>
