<script lang="ts" generics="T extends string | number">
	interface Props {
		label: string;
		options: { value: T; label: string }[];
		value: T;
		onchange?: (value: T) => void;
	}

	let { label, options, value = $bindable(), onchange }: Props = $props();

	function pick(v: T) {
		value = v;
		onchange?.(v);
	}

	function key(e: KeyboardEvent) {
		const i = options.findIndex((o) => o.value === value);
		const next = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : null;
		if (next === null) return;
		e.preventDefault();
		const o = options[(next + options.length) % options.length];
		pick(o.value);
		(e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-value="${o.value}"]`)?.focus();
	}
</script>

<div class="dfg-segmented" role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key}>
	{#each options as o (o.value)}
		<button
			type="button"
			class="dfg-segmented-item"
			role="radio"
			data-value={o.value}
			aria-checked={o.value === value}
			tabindex={o.value === value ? 0 : -1}
			onclick={() => pick(o.value)}>{o.label}</button
		>
	{/each}
</div>
