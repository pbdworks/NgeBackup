<script lang="ts">
	import { fade } from 'svelte/transition';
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

<div class="flex flex-col gap-3">
	<section class="flex flex-col gap-2.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-3.5">
		<h2 class="font-display text-xs font-semibold uppercase tracking-[0.06em] text-[var(--color-ink-muted)]">
			{$t('settings.destinations')}
		</h2>

		<div class="flex flex-col gap-2">
			{#if settings.destinations.length === 0}
				<p class="text-xs text-[var(--color-ink-muted)]">{$t('settings.noDest')}</p>
			{:else}
				{#each settings.destinations as dest (dest.id)}
					<div class="flex items-center justify-between gap-3 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 py-2.5 transition-colors duration-150 hover:border-[var(--color-ink-muted)]">
						<div class="flex min-w-0 flex-1 flex-col gap-0.5">
							<div class="flex items-center gap-2">
								<span class="truncate text-[13px] font-medium leading-[18px] text-[var(--color-ink)]">
									{dest.name}
								</span>
								<span
									class="shrink-0 rounded-full px-[7px] py-[1px] text-[10px] font-medium leading-[14px] {dest.online
										? 'border border-[var(--color-ink)] bg-[var(--color-ink)] text-[var(--color-on-accent)]'
										: 'border border-[var(--color-border)] bg-[var(--color-subtle)] text-[var(--color-ink-muted)]'}"
								>
									{dest.online ? $t('settings.online') : $t('settings.offline')}
								</span>
							</div>
							<p class="truncate font-mono text-[10px] leading-[14px] text-[var(--color-ink-muted)]">
								{dest.path}
							</p>
						</div>
						<button
							type="button"
							onclick={() => handleRemoveDestination(dest.id)}
							class="shrink-0 cursor-pointer rounded-[var(--radius-sm)] px-2 py-1 text-[11px] font-medium text-[var(--color-ink-muted)] transition-all duration-150 hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)] active:scale-[0.97]"
						>
							{$t('settings.remove')}
						</button>
					</div>
				{/each}
			{/if}
		</div>

		<div class="h-px w-full bg-[var(--color-border)]"></div>

		<div class="flex flex-col gap-2">
			<input
				type="text"
				bind:value={newDestName}
				placeholder={$t('settings.destNamePlaceholder')}
				aria-label={$t('settings.destName')}
				class="h-9 w-full rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)]"
			/>
			<div class="grid grid-cols-[1fr_auto] gap-2">
				<input
					type="text"
					bind:value={newDestPath}
					placeholder={$t('settings.destPath')}
					class="h-9 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 font-mono text-xs text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)]"
				/>
				<button
					type="button"
					onclick={handlePickFolder}
					class="inline-flex h-9 shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.97]"
				>
					{$t('settings.chooseFolder')}
				</button>
			</div>
			<button
				type="button"
				disabled={!newDestName.trim() || !newDestPath.trim()}
				onclick={handleAddDestination}
				class="inline-flex h-[34px] w-full cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] text-[13px] font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.98] disabled:pointer-events-none disabled:opacity-40"
			>
				{$t('settings.addDest')}
			</button>
		</div>
	</section>

	<section class="flex flex-col gap-2.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-3.5">
		<h2 class="font-display text-xs font-semibold uppercase tracking-[0.06em] text-[var(--color-ink-muted)]">
			{$t('settings.preferences')}
		</h2>

		<div class="flex flex-col gap-3">
			<div class="flex flex-col gap-1.5">
				<label class="text-xs font-medium text-[var(--color-ink)]" for="lang-select">
					{$t('settings.language')}
				</label>
				<select
					id="lang-select"
					bind:value={language}
					class="h-9 w-full rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] text-[var(--color-ink)]"
				>
					<option value="auto">{$t('settings.langAuto')}</option>
					<option value="id">{$t('settings.langId')}</option>
					<option value="en">{$t('settings.langEn')}</option>
				</select>
			</div>

			<label class="inline-flex cursor-pointer items-center gap-2 text-[13px] leading-[18px] text-[var(--color-ink)]">
				<input type="checkbox" bind:checked={autostart} />
				<span>{$t('settings.autostart')}</span>
			</label>

			<label class="inline-flex cursor-pointer items-center gap-2 text-[13px] leading-[18px] text-[var(--color-ink)]">
				<input type="checkbox" bind:checked={ejectAfter} />
				<span>{$t('settings.defaultEject')}</span>
			</label>

			<div class="flex items-center gap-2.5 pt-0.5">
				<button
					type="button"
					onclick={handleSavePreferences}
					class="inline-flex h-[34px] flex-1 cursor-pointer items-center justify-center rounded-[var(--radius-md)] bg-[var(--color-accent)] px-4 text-[13px] font-medium tracking-[-0.01em] text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.98]"
				>
					{$t('settings.save')}
				</button>
				{#if savedNotice}
					<span transition:fade={{ duration: 160 }} class="shrink-0 text-[11px] font-medium text-[var(--color-ink)]">
						{$t('settings.saved')}
					</span>
				{/if}
			</div>
		</div>
	</section>
</div>
