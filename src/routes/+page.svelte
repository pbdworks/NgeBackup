<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import CardView from '$lib/components/CardView.svelte';
	import HistoryView from '$lib/components/HistoryView.svelte';
	import LogoMark from '$lib/components/LogoMark.svelte';
	import SettingsView from '$lib/components/SettingsView.svelte';
	import { languageSetting, t } from '$lib/i18n';
	import type {
		BackupHistoryRow,
		BackupProgress,
		BackupReport,
		Card,
		Settings
	} from '$lib/types';

	type Tab = 'cards' | 'history' | 'settings';
	let activeTab = $state<Tab>('cards');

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

	async function refreshHistory() {
		try {
			history = await api.getHistory(50);
		} catch {
			// Ignore outside Tauri runtime
		}
	}

	onMount(() => {
		const unsubs: Array<() => void> = [];

		(async () => {
			try {
				const [loadedSettings, loadedCards] = await Promise.all([
					api.getSettings(),
					api.listCards()
				]);
				settings = loadedSettings;
				languageSetting.set(loadedSettings.language);
				cards = loadedCards;
				await refreshHistory();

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
				class="flex items-center gap-[2px] rounded-full border border-[var(--color-border)] bg-[var(--color-subtle)] p-[3px]"
				aria-label={$t('app.name')}
			>
				{#each ['cards', 'history', 'settings'] as tab}
					<button
						type="button"
						onclick={() => {
							activeTab = tab as Tab;
							if (tab === 'history') refreshHistory();
						}}
						class="inline-flex cursor-pointer items-center justify-center rounded-full px-2.5 py-1 text-xs leading-4 transition-colors {activeTab === tab
							? 'bg-[var(--color-surface)] font-semibold text-[var(--color-ink)] shadow-[0_1px_2px_rgba(0,0,0,0.08)]'
							: 'font-medium text-[var(--color-ink-muted)] hover:text-[var(--color-ink)]'}"
					>
						<span>{$t(`tabs.${tab}`)}</span>
						{#if tab === 'cards' && cards.length > 0}
							<span class="ml-1 inline-flex items-center justify-center rounded-full bg-[var(--color-accent-soft)] px-[5px] font-mono text-[10px] font-medium leading-[15px] text-[var(--color-ink)]">
								{cards.length}
							</span>
						{/if}
					</button>
				{/each}
			</nav>
		</div>
	</header>

	<main class="flex-1 p-4">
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
			<HistoryView {history} />
		{:else}
			<SettingsView
				{settings}
				onUpdated={(next) => {
					settings = next;
				}}
			/>
		{/if}
	</main>
</div>
