<script lang="ts">
	const paths = {
		overview: 'M4 13h6V4H4zM14 20h6v-9h-6zM4 20h6v-3H4zM14 7h6V4h-6z',
		projects: 'M4 7l8-4 8 4-8 4zM4 12l8 4 8-4M4 17l8 4 8-4',
		audience: 'M8 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM2 20c0-3.3 2.7-6 6-6s6 2.7 6 6M16 11a3 3 0 1 0 0-6M22 20c0-3.3-2.2-5.7-5-6',
		releases: 'M12 3v12M7 10l5 5 5-5M5 21h14',
		refresh: 'M20 12a8 8 0 1 1-2.3-5.7M20 4v5h-5',
		signout: 'M15 4h3a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-3M10 16l-4-4 4-4M6 12h10',
		external: 'M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4',
		back: 'M15 18l-6-6 6-6'
	};

	interface Props {
		name: keyof typeof paths;
		size?: number;
	}

	let { name, size = 18 }: Props = $props();
</script>

<svg class="tl-nav-icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
	<path d={paths[name]} />
</svg>
