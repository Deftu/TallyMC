<script lang="ts">
	import 'defign/fonts.css';
	import '../app.css';
	import { page } from '$app/state';
	import { api, ApiError, handleUnauthorized } from '#lib/api.ts';
	import Icon from '#lib/components/Icon.svelte';
	import { refresh } from '#lib/resource.svelte.ts';

	let { children } = $props();

	let status = $state<'checking' | 'signed-in' | 'signed-out' | 'offline'>('checking');
	let authRequired = $state(true);
	let password = $state('');
	let loginError = $state<string | null>(null);
	let signingIn = $state(false);
	let collecting = $state(false);

	handleUnauthorized(() => (status = 'signed-out'));

	$effect(() => {
		api
			.session()
			.then((s) => {
				authRequired = s.auth_required;
				status = s.signed_in ? 'signed-in' : 'signed-out';
			})
			.catch(() => (status = 'offline'));
	});

	async function signIn(e: SubmitEvent) {
		e.preventDefault();
		signingIn = true;
		loginError = null;
		try {
			await api.login(password);
			password = '';
			status = 'signed-in';
		} catch (err) {
			loginError = err instanceof ApiError ? err.message : "Couldn't sign in.";
		} finally {
			signingIn = false;
		}
	}

	async function signOut() {
		await api.logout().catch(() => {});
		status = 'signed-out';
	}

	async function collectNow() {
		collecting = true;
		try {
			await api.collect();
			// Collection runs in the background; pick up what's landed after a while.
			setTimeout(() => refresh.tick++, 20_000);
			setTimeout(() => {
				refresh.tick++;
				collecting = false;
			}, 60_000);
		} catch {
			collecting = false;
		}
	}

	const nav = [
		{ href: '/', label: 'Overview', icon: 'overview' },
		{ href: '/projects', label: 'Projects', icon: 'projects' },
		{ href: '/audience', label: 'Audience', icon: 'audience' },
		{ href: '/releases', label: 'Releases', icon: 'releases' }
	] as const;

	const current = (href: string) => (href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href));
</script>

{#if status === 'signed-in'}
	<div class="dfg-frame tl-frame">
		<nav class="dfg-sidebar" aria-label="Main">
			<div class="tl-brand">
				<span class="tl-brand-mark" aria-hidden="true">T</span>
				<span class="dfg-wordmark">TallyMC</span>
			</div>
			{#each nav as item (item.href)}
				<a class="dfg-nav-item" href={item.href} aria-current={current(item.href) ? 'page' : undefined}>
					<Icon name={item.icon} />
					{item.label}
				</a>
			{/each}
			<div class="tl-sidebar-foot">
				<button type="button" class="dfg-nav-item" onclick={collectNow} disabled={collecting}>
					<Icon name="refresh" />
					{collecting ? 'Checking…' : 'Check now'}
				</button>
				{#if authRequired}
					<button type="button" class="dfg-nav-item" onclick={signOut}>
						<Icon name="signout" />
						Sign out
					</button>
				{/if}
			</div>
		</nav>
		<main class="dfg-page tl-page" id="main">
			{@render children()}
		</main>
	</div>
{:else if status === 'signed-out'}
	<div class="tl-login">
		<form class="dfg-card" onsubmit={signIn}>
			<div class="tl-brand" style="padding: 0">
				<span class="tl-brand-mark" aria-hidden="true">T</span>
				<h1 class="dfg-heading-3">TallyMC</h1>
			</div>
			<label class="dfg-field">
				<span class="dfg-field-label">Password</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input class="dfg-input" type="password" autocomplete="current-password" bind:value={password} autofocus required />
				{#if loginError}<span class="dfg-field-error">{loginError}</span>{/if}
			</label>
			<button class="dfg-button dfg-button-primary" type="submit" disabled={signingIn}>{signingIn ? 'Signing in…' : 'Sign in'}</button>
		</form>
	</div>
{:else if status === 'offline'}
	<div class="tl-login">
		<div class="dfg-card dfg-card-body">
			<p class="dfg-body-base">Couldn't reach the TallyMC server. Check that it's running, then reload the page.</p>
		</div>
	</div>
{/if}
