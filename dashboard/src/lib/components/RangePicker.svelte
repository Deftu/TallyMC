<script lang="ts">
	import { rangeOptions, scope, setDays } from '#lib/scope.svelte.ts';
	import Segmented from './Segmented.svelte';
</script>

<Segmented label="Date range" options={rangeOptions} value={scope.days} onchange={setDays} />
