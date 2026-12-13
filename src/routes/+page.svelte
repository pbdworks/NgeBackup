<script lang="ts">
	import { onMount } from 'svelte';
	import { api } from '$lib/api';
	import CardView from '$lib/components/CardView.svelte';
	import HistoryView from '$lib/components/HistoryView.svelte';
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

<div class="flex min-h-screen flex-col">
	<header class="sticky top-0 z-10 border-b border-slate-200 bg-white/95 px-3 py-2 backdrop-blur dark:border-slate-800 dark:bg-slate-900/95">
		<div class="flex items-center justify-between">
			<div class="flex items-center gap-2">
				<div class="flex h-6 w-6 items-center justify-center rounded-md bg-blue-600 text-xs font-bold text-white">
					N
				</div>
				<h1 class="text-sm font-bold tracking-tight">{$t('app.name')}</h1>
			</div>
			<nav class="flex gap-1">
				{#each ['cards', 'history', 'settings'] as tab}
					<button
						type="button"
						onclick={() => {
							activeTab = tab as Tab;
							if (tab === 'history') refreshHistory();
						}}
						class="rounded-md px-2.5 py-1 text-xs font-medium transition {activeTab === tab
							? 'bg-blue-600 text-white'
							: 'text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800'}"
					>
						{$t(`tabs.${tab}`)}
						{#if tab === 'cards' && cards.length > 0}
							<span class="ml-1 rounded-full bg-black/15 px-1.5 text-[10px] dark:bg-white/15">
								{cards.length}
							</span>
						{/if}
					</button>
				{/each}
			</nav>
		</div>
	</header>

	<main class="flex-1 p-3">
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
