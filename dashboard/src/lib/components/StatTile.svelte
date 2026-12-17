<script lang="ts">
	import { change, percent } from '#lib/format.ts';
	import Sparkline from './Sparkline.svelte';

	interface Props {
		label: string;
		value: string;
		current?: number;
		previous?: number;
		/** Names the period the change is measured against, e.g. "the 30 days before". */
		against?: string;
		trend?: number[];
		note?: string;
	}

	let { label, value, current, previous, against, trend, note }: Props = $props();

	const delta = $derived(current !== undefined && previous !== undefined ? change(current, previous) : null);
</script>

<div class="dfg-card tl-stat">
	<div class="tl-stat-label dfg-label-sm dfg-text-muted">{label}</div>
	<div class="tl-stat-main">
		<div class="tl-stat-value">{value}</div>
		{#if trend}<Sparkline values={trend} />{/if}
	</div>
	{#if delta !== null}
		<div class="tl-stat-delta dfg-body-sm" class:dfg-text-success={delta > 0.005} class:dfg-text-error={delta < -0.005}>
			<span aria-hidden="true">{delta > 0.005 ? '▲' : delta < -0.005 ? '▼' : '•'}</span>
			{percent(delta, true)} <span class="dfg-text-muted">vs {against}</span>
		</div>
	{:else if note}
		<div class="tl-stat-delta dfg-body-sm dfg-text-muted">{note}</div>
	{/if}
</div>
