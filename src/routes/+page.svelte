<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { cubicOut } from 'svelte/easing';
	import { fly } from 'svelte/transition';
	import { api } from '$lib/api';
	import CardView from '$lib/components/CardView.svelte';
	import HistoryView from '$lib/components/HistoryView.svelte';
	import LogoMark from '$lib/components/LogoMark.svelte';
	import SettingsView from '$lib/components/SettingsView.svelte';
	import { languageSetting, t } from '$lib/i18n';
	import type {
		AppVersionInfo,
		BackupHistoryRow,
		BackupProgress,
		BackupReport,
		Card,
		Settings,
		UpdateInfo
	} from '$lib/types';

	type Tab = 'cards' | 'history' | 'settings';
	const TABS: readonly Tab[] = ['cards', 'history', 'settings'];

	let activeTab = $state<Tab>('cards');
	let slideDir = $state<1 | -1>(1);
	let prefersReducedMotion = $state(false);

	let navEl = $state<HTMLElement | null>(null);
	let tabEls = $state<Record<Tab, HTMLButtonElement | null>>({
		cards: null,
		history: null,
		settings: null
	});
	let indicatorLeft = $state(0);
	let indicatorWidth = $state(0);

	let cards = $state<Card[]>([]);
	let settings = $state<Settings>({
		destinations: [],
		last_destination_id: null,
		language: 'auto',
		autostart: true,
		eject_after: true
	});
	let history = $state<BackupHistoryRow[]>([]);
	let progress = $state<BackupProgress | null>(null);
	let lastReport = $state<BackupReport | null>(null);
	let errorBanner = $state<string | null>(null);
	let appVersion = $state<AppVersionInfo | null>(null);
	let updateInfo = $state<UpdateInfo | null>(null);

	function selectTab(next: Tab) {
		if (next === activeTab) return;
		slideDir = TABS.indexOf(next) > TABS.indexOf(activeTab) ? 1 : -1;
		activeTab = next;
		if (next === 'history') {
			refreshHistory();
		}
	}

	function updateIndicator() {
		const el = tabEls[activeTab];
		if (!el) return;
		indicatorLeft = el.offsetLeft;
		indicatorWidth = el.offsetWidth;
	}

	$effect(() => {
		const _deps = [
			activeTab,
			cards.length,
			$t('tabs.cards'),
			$t('tabs.history'),
			$t('tabs.settings')
		];
		void _deps;
		void tick().then(updateIndicator);
	});

	async function refreshHistory() {
		try {
			history = await api.getHistory(50);
		} catch {
			// Ignore outside Tauri runtime
		}
	}

	onMount(() => {
		const unsubs: Array<() => void> = [];

		const mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
		prefersReducedMotion = mediaQuery.matches;
		const onMotionChange = (e: MediaQueryListEvent) => {
			prefersReducedMotion = e.matches;
		};
		mediaQuery.addEventListener('change', onMotionChange);

		let resizeObserver: ResizeObserver | null = null;
		if (navEl && typeof ResizeObserver !== 'undefined') {
			resizeObserver = new ResizeObserver(() => updateIndicator());
			resizeObserver.observe(navEl);
		}
		updateIndicator();

		let updateTimer: ReturnType<typeof setTimeout> | null = null;

		(async () => {
			try {
				const [loadedSettings, loadedCards, loadedVersion] = await Promise.all([
					api.getSettings(),
					api.listCards(),
					api.getAppVersion().catch(() => null)
				]);
				settings = loadedSettings;
				languageSetting.set(loadedSettings.language);
				cards = loadedCards;
				appVersion = loadedVersion;
				await refreshHistory();

				updateTimer = setTimeout(() => {
					api.checkForUpdates()
						.then((info) => {
							updateInfo = info;
						})
						.catch(() => {
							// Ignore silent startup check failures when offline
						});
				}, 2500);

				unsubs.push(
					await api.onCardsChanged((next) => {
						cards = next;
					})
				);
				unsubs.push(
					await api.onBackupProgress((p) => {
						progress = p;
					})
				);
				unsubs.push(
					await api.onBackupFinished((rep) => {
						progress = null;
						lastReport = rep;
						errorBanner = null;
						refreshHistory();
					})
				);
				unsubs.push(
					await api.onBackupError((err) => {
						progress = null;
						errorBanner = err.error;
						refreshHistory();
					})
				);
			} catch {
				// Running in browser preview without Tauri backend
			}
		})();

		return () => {
			if (updateTimer) clearTimeout(updateTimer);
			mediaQuery.removeEventListener('change', onMotionChange);
			resizeObserver?.disconnect();
			for (const u of unsubs) u();
		};
	});
</script>

<div class="flex min-h-screen flex-col bg-[var(--color-canvas)] text-[var(--color-ink)]">
	<header class="sticky top-0 z-10 border-b border-[var(--color-border)] bg-[var(--color-surface)]/95 px-4 py-2.5 backdrop-blur">
		<div class="flex items-center justify-between gap-2">
			<div class="flex items-center gap-2">
				<LogoMark size="sm" />
				<h1 class="font-display text-[15px] font-semibold leading-5 tracking-[-0.03em] text-[var(--color-ink)]">
					{$t('app.name')}
				</h1>
			</div>
			<nav
				bind:this={navEl}
				class="relative flex items-center gap-[2px] rounded-full border border-[var(--color-border)] bg-[var(--color-subtle)] p-[3px]"
				aria-label={$t('app.name')}
			>
				<span
					aria-hidden="true"
					class="pointer-events-none absolute top-[3px] bottom-[3px] left-0 z-0 rounded-full bg-[var(--color-surface)] shadow-[0_1px_2px_rgba(0,0,0,0.08)] transition-[transform,width] duration-250 ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none"
					style="width: {indicatorWidth}px; transform: translateX({indicatorLeft}px); opacity: {indicatorWidth > 0 ? 1 : 0};"
				></span>
				{#each TABS as tab}
					<button
						type="button"
						bind:this={tabEls[tab]}
						onclick={() => selectTab(tab)}
						class="relative z-10 inline-flex cursor-pointer items-center justify-center rounded-full px-2.5 py-1 text-xs leading-4 transition-colors {activeTab === tab
							? `${indicatorWidth === 0 ? 'bg-[var(--color-surface)] shadow-[0_1px_2px_rgba(0,0,0,0.08)] ' : ''}font-semibold text-[var(--color-ink)]`
							: 'font-medium text-[var(--color-ink-muted)] hover:text-[var(--color-ink)]'}"
					>
						<span>{$t(`tabs.${tab}`)}</span>
						{#if tab === 'cards' && cards.length > 0}
							<span class="ml-1 inline-flex items-center justify-center rounded-full bg-[var(--color-accent-soft)] px-[5px] font-mono text-[10px] font-medium leading-[15px] text-[var(--color-ink)]">
								{cards.length}
							</span>
						{/if}
						{#if tab === 'settings' && updateInfo?.update_available}
							<span
								class="ml-1.5 h-1.5 w-1.5 rounded-full bg-[var(--color-ink)]"
								aria-hidden="true"
							></span>
						{/if}
					</button>
				{/each}
			</nav>
		</div>
	</header>

	<main class="relative flex-1 overflow-x-hidden p-4">
		<div class="grid">
			{#key activeTab}
				<div
					class="col-start-1 row-start-1 min-w-0"
					in:fly={{
						x: prefersReducedMotion ? 0 : slideDir * 48,
						duration: prefersReducedMotion ? 0 : 240,
						easing: cubicOut
					}}
					out:fly={{
						x: prefersReducedMotion ? 0 : -slideDir * 48,
						duration: prefersReducedMotion ? 0 : 200,
						easing: cubicOut
					}}
				>
					{#if activeTab === 'cards'}
						<CardView
							{cards}
							{settings}
							{progress}
							{lastReport}
							{errorBanner}
							onClearReport={() => {
								lastReport = null;
								errorBanner = null;
							}}
						/>
					{:else if activeTab === 'history'}
						<HistoryView
							{history}
							onHistoryChange={(next) => {
								history = next;
							}}
						/>
					{:else}
						<SettingsView
							{settings}
							{appVersion}
							{updateInfo}
							onUpdated={(next) => {
								settings = next;
							}}
							onUpdateInfoChange={(next) => {
								updateInfo = next;
							}}
						/>
					{/if}
				</div>
			{/key}
		</div>
	</main>
</div>
