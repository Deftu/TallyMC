<script lang="ts">
	interface Props {
		values: number[];
		width?: number;
		height?: number;
	}

	let { values, width = 96, height = 28 }: Props = $props();

	const points = $derived.by(() => {
		const max = Math.max(...values, 0) || 1;
		const n = values.length;
		return values.map((v, i) => [n <= 1 ? width / 2 : (i / (n - 1)) * (width - 4) + 2, height - 2 - (v / max) * (height - 4)] as const);
	});
	const d = $derived(points.map(([x, y], i) => `${i ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`).join(''));
	const last = $derived(points[points.length - 1]);
</script>

{#if values.length > 1}
	<svg class="tl-spark" {width} {height} aria-hidden="true">
		<path {d} fill="none" stroke="var(--dfg-text-muted)" stroke-opacity="0.55" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" />
		{#if last}<circle cx={last[0]} cy={last[1]} r="2.5" fill="var(--dfg-accent-solid)" />{/if}
	</svg>
{/if}
