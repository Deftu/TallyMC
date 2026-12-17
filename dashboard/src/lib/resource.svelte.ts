import { ApiError } from './api.ts';

export const refresh = $state({ tick: 0 });

/**
 * Loads data and reloads it whenever reactive state read by `fetcher` changes. Old data stays on
 * screen while new data loads, so charts dim instead of jumping.
 */
export function resource<T>(fetcher: () => Promise<T>) {
	const state = $state<{ data: T | undefined; error: string | null; loading: boolean }>({
		data: undefined,
		error: null,
		loading: true
	});

	$effect(() => {
		void refresh.tick;
		let cancelled = false;
		state.loading = true;
		fetcher()
			.then((data) => {
				if (cancelled) return;
				state.data = data;
				state.error = null;
			})
			.catch((e) => {
				if (!cancelled) state.error = e instanceof ApiError ? e.message : 'Something went wrong loading this.';
			})
			.finally(() => {
				if (!cancelled) state.loading = false;
			});
		return () => {
			cancelled = true;
		};
	});

	return state;
}
