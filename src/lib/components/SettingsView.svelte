<script lang="ts">
	import { api } from '$lib/api';
	import { languageSetting, t } from '$lib/i18n';
	import type { Settings } from '$lib/types';

	let {
		settings,
		onUpdated
	}: {
		settings: Settings;
		onUpdated: (next: Settings) => void;
	} = $props();

	let newDestName = $state('');
	let newDestPath = $state('');
	let language = $state<Settings['language']>('auto');
	let autostart = $state(true);
	let ejectAfter = $state(true);
	let savedNotice = $state(false);

	$effect(() => {
		language = settings.language;
		autostart = settings.autostart;
		ejectAfter = settings.eject_after;
	});

	async function handlePickFolder() {
		const picked = await api.pickDirectory();
		if (picked) {
			newDestPath = picked;
			if (!newDestName.trim()) {
				const parts = picked.split('/').filter(Boolean);
				newDestName = parts[parts.length - 1] ?? '';
			}
		}
	}

	async function handleAddDestination() {
		if (!newDestName.trim() || !newDestPath.trim()) return;
		const updated = await api.addDestination(newDestName.trim(), newDestPath.trim());
		newDestName = '';
		newDestPath = '';
		onUpdated(updated);
	}

	async function handleRemoveDestination(id: string) {
		const updated = await api.removeDestination(id);
		onUpdated(updated);
	}

	async function handleSavePreferences() {
		const next: Settings = {
			...settings,
			language,
			autostart,
			eject_after: ejectAfter
		};
		const updated = await api.saveSettings(next);
		languageSetting.set(updated.language);
		onUpdated(updated);
		savedNotice = true;
		setTimeout(() => {
			savedNotice = false;
		}, 2000);
	}
</script>

<div class="space-y-4">
	<section class="rounded-xl border border-slate-200 bg-white p-3.5 dark:border-slate-800 dark:bg-slate-900">
		<h2 class="text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
			{$t('settings.destinations')}
		</h2>

		<div class="mt-2.5 space-y-2">
			{#if settings.destinations.length === 0}
				<p class="text-xs text-slate-500 dark:text-slate-400">{$t('settings.noDest')}</p>
			{:else}
				{#each settings.destinations as dest (dest.id)}
					<div class="flex items-center justify-between gap-2 rounded-lg border border-slate-200 px-2.5 py-2 text-xs dark:border-slate-800">
						<div class="min-w-0">
							<div class="flex items-center gap-1.5">
								<span class="font-medium">{dest.name}</span>
								<span
									class="rounded px-1.5 py-0.5 text-[10px] {dest.online
										? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-900/50 dark:text-emerald-300'
										: 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400'}"
								>
									{dest.online ? $t('settings.online') : $t('settings.offline')}
								</span>
							</div>
							<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">{dest.path}</p>
						</div>
						<button
							type="button"
							onclick={() => handleRemoveDestination(dest.id)}
							class="shrink-0 rounded px-2 py-1 text-[11px] text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/40"
						>
							{$t('settings.remove')}
						</button>
					</div>
				{/each}
			{/if}
		</div>

		<div class="mt-3 space-y-2 border-t border-slate-200 pt-3 dark:border-slate-800">
			<input
				type="text"
				bind:value={newDestName}
				placeholder={$t('settings.destNamePlaceholder')}
				aria-label={$t('settings.destName')}
				class="w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
			/>
			<div class="flex gap-1.5">
				<input
					type="text"
					bind:value={newDestPath}
					placeholder={$t('settings.destPath')}
					class="flex-1 rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
				/>
				<button
					type="button"
					onclick={handlePickFolder}
					class="shrink-0 rounded-md border border-slate-300 px-2.5 py-1.5 text-xs hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
				>
					{$t('settings.chooseFolder')}
				</button>
			</div>
			<button
				type="button"
				disabled={!newDestName.trim() || !newDestPath.trim()}
				onclick={handleAddDestination}
				class="w-full rounded-md bg-slate-800 py-1.5 text-xs font-medium text-white hover:bg-slate-700 disabled:opacity-40 dark:bg-slate-700 dark:hover:bg-slate-600"
			>
				{$t('settings.addDest')}
			</button>
		</div>
	</section>

	<section class="rounded-xl border border-slate-200 bg-white p-3.5 text-xs dark:border-slate-800 dark:bg-slate-900">
		<h2 class="font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
			{$t('settings.preferences')}
		</h2>

		<div class="mt-3 space-y-3">
			<div>
				<label class="mb-1 block font-medium" for="lang-select">{$t('settings.language')}</label>
				<select
					id="lang-select"
					bind:value={language}
					class="w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 dark:border-slate-700 dark:bg-slate-800"
				>
					<option value="auto">{$t('settings.langAuto')}</option>
					<option value="id">{$t('settings.langId')}</option>
					<option value="en">{$t('settings.langEn')}</option>
				</select>
			</div>

			<label class="flex items-center gap-2">
				<input type="checkbox" bind:checked={autostart} class="rounded" />
				<span>{$t('settings.autostart')}</span>
			</label>

			<label class="flex items-center gap-2">
				<input type="checkbox" bind:checked={ejectAfter} class="rounded" />
				<span>{$t('settings.defaultEject')}</span>
			</label>

			<div class="flex items-center gap-2">
				<button
					type="button"
					onclick={handleSavePreferences}
					class="flex-1 rounded-lg bg-blue-600 py-2 font-semibold text-white hover:bg-blue-700"
				>
					{$t('settings.save')}
				</button>
				{#if savedNotice}
					<span class="text-[11px] text-emerald-600 dark:text-emerald-400">
						{$t('settings.saved')}
					</span>
				{/if}
			</div>
		</div>
	</section>
</div>
