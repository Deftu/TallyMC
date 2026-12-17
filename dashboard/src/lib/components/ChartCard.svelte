<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { ChartSeries, Grain } from '#lib/chart.ts';
	import { count, day, money } from '#lib/format.ts';
	import Segmented from './Segmented.svelte';

	interface Props {
		title: string;
		subtitle?: string;
		/** Rows for the table view. When omitted the card has no table toggle. */
		table?: { days: string[]; series: ChartSeries[]; isMoney?: boolean; grain?: Grain; dates?: boolean };
		legend?: { label: string; color: string; shape?: 'line' | 'box' }[];
		loading?: boolean;
		empty?: string | null;
		actions?: Snippet;
		children: Snippet;
	}

	let { title, subtitle, table, legend, loading = false, empty = null, actions, children }: Props = $props();
	let view = $state<'chart' | 'table'>('chart');

	const fmt = (v: number) => (table?.isMoney ? money(v) : count(Math.round(v)));
	const rowLabel = (iso: string) => {
		if (table?.dates === false) return iso;
		if (table?.grain === 'month') return day(iso, { month: 'long', year: 'numeric' });
		if (table?.grain === 'week') return `Week of ${day(iso, { month: 'short', day: 'numeric', year: 'numeric' })}`;
		return day(iso, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' });
	};
</script>

<section class="dfg-card tl-card" class:tl-loading={loading}>
	<header class="tl-card-head">
		<div>
			<h2 class="dfg-heading-4">{title}</h2>
			{#if subtitle}<p class="dfg-body-sm dfg-text-muted">{subtitle}</p>{/if}
		</div>
		<div class="tl-card-actions">
			{@render actions?.()}
			{#if table && !empty}
				<Segmented
					label="Show as"
					options={[
						{ value: 'chart', label: 'Chart' },
						{ value: 'table', label: 'Table' }
					]}
					bind:value={view}
				/>
			{/if}
		</div>
	</header>

	{#if legend && legend.length > 1 && view === 'chart' && !empty}
		<ul class="tl-legend">
			{#each legend as item (item.label)}
				<li>
					<span class={item.shape === 'line' ? 'tl-key-line' : 'tl-key-box'} style:background={item.color}></span>
					{item.label}
				</li>
			{/each}
		</ul>
	{/if}

	{#if empty}
		<p class="tl-empty dfg-body-sm dfg-text-muted">{empty}</p>
	{:else if view === 'table' && table}
		<div class="tl-table-scroll">
			<table class="dfg-table">
				<thead>
					<tr>
						<th scope="col">{table.dates === false ? 'Item' : 'Date'}</th>
						{#each table.series as s (s.key)}<th scope="col" class="dfg-numeric">{s.label}</th>{/each}
					</tr>
				</thead>
				<tbody>
					{#each table.days as d, i (d)}
						<tr>
							<td>{rowLabel(d)}</td>
							{#each table.series as s (s.key)}<td class="dfg-numeric">{fmt(s.values[i] ?? 0)}</td>{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{:else}
		{@render children()}
	{/if}
</section>
