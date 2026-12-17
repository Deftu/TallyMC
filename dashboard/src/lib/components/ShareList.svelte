<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { BreakdownRow } from '#lib/api.ts';
	import { count, percent, platformColor, platformName } from '#lib/format.ts';

	interface Props {
		rows: BreakdownRow[];
		total: number;
		label: (value: string) => string;
		/** Rows under this share get a "Small" tag. */
		lowShare?: number;
		limit?: number;
		/** Downloads that reported no value, shown below the list instead of as a share. */
		unknown?: number;
		/** Finishes "N downloads (x% of all) …", e.g. "had no loader". */
		unknownText?: string;
		/** Extra line under a row. */
		detail?: Snippet<[BreakdownRow]>;
	}

	let { rows, total, label, lowShare, limit = 12, unknown = 0, unknownText = 'reported nothing here', detail }: Props = $props();

	let expanded = $state(false);
	const shown = $derived(expanded ? rows : rows.slice(0, limit));
	const max = $derived(Math.max(...rows.map((r) => r.downloads), 1));
	const twoPlatforms = $derived(rows.some((r) => r.modrinth > 0) && rows.some((r) => r.curseforge > 0));
</script>

{#if twoPlatforms}
	<ul class="tl-legend">
		{#each ['modrinth', 'curseforge'] as p (p)}
			<li><span class="tl-key-box" style:background={platformColor[p]}></span>{platformName[p]}</li>
		{/each}
	</ul>
{/if}

<ul class="tl-share">
	{#each shown as r (r.value)}
		{@const share = total > 0 ? r.downloads / total : 0}
		<li class="tl-share-row" title="{label(r.value)}: {count(Math.round(r.downloads))} downloads ({percent(share)})">
			<span class="tl-share-name dfg-label-base">
				{label(r.value)}
				{#if lowShare !== undefined && share < lowShare}<span class="dfg-tag">Small</span>{/if}
			</span>
			<span class="tl-share-track">
				{#each [['modrinth', r.modrinth], ['curseforge', r.curseforge]] as [p, v] (p)}
					{#if (v as number) > 0}
						<span class="tl-share-fill" style:width="{((v as number) / max) * 100}%" style:background={platformColor[p as string]}></span>
					{/if}
				{/each}
			</span>
			<span class="tl-share-value dfg-tabular">{percent(share)}</span>
			<span class="tl-share-count dfg-tabular dfg-text-muted">{count(Math.round(r.downloads))}</span>
			{#if detail}<span class="tl-share-detail dfg-body-sm dfg-text-muted">{@render detail(r)}</span>{/if}
		</li>
	{/each}
</ul>
{#if unknown > 0}
	<p class="dfg-body-sm dfg-text-muted tl-share-note">
		{count(Math.round(unknown))} downloads ({percent(unknown / (total + unknown))} of all) {unknownText}.{#if rows.length > 0}{' '}The shares above leave them out.{/if}
	</p>
{/if}
{#if rows.length > limit}
	<button type="button" class="dfg-button dfg-button-ghost dfg-button-sm tl-share-more" onclick={() => (expanded = !expanded)}>
		{expanded ? 'Show fewer' : `Show all ${rows.length}`}
	</button>
{/if}
