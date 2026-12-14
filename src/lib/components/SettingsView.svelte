<script lang="ts">
	import { onMount } from 'svelte';
	import { fade } from 'svelte/transition';
	import { api, formatBytes } from '$lib/api';
	import { languageSetting, t } from '$lib/i18n';
	import type { AppVersionInfo, Settings, UpdateInfo, UpdateProgress } from '$lib/types';

	let {
		settings,
		appVersion = null,
		updateInfo = null,
		onUpdated,
		onUpdateInfoChange
	}: {
		settings: Settings;
		appVersion?: AppVersionInfo | null;
		updateInfo?: UpdateInfo | null;
		onUpdated: (next: Settings) => void;
		onUpdateInfoChange?: (next: UpdateInfo) => void;
	} = $props();

	let newDestName = $state('');
	let newDestPath = $state('');
	let language = $state<Settings['language']>('auto');
	let autostart = $state(true);
	let ejectAfter = $state(true);
	let savedNotice = $state(false);

	let checkingUpdate = $state(false);
	let checkedManually = $state(false);
	let updating = $state(false);
	let updateProgress = $state<UpdateProgress | null>(null);
	let updateError = $state<string | null>(null);

	onMount(() => {
		let unsub: (() => void) | undefined;
		api.onUpdateProgress((p) => {
			updateProgress = p;
		})
			.then((u) => {
				unsub = u;
			})
			.catch(() => {
				// Ignore outside Tauri runtime
			});
		return () => {
			unsub?.();
		};
	});

	async function handleCheckUpdates() {
		checkingUpdate = true;
		checkedManually = true;
		updateError = null;
		try {
			const res = await api.checkForUpdates();
			onUpdateInfoChange?.(res);
		} catch (e) {
			updateError = String(e);
		} finally {
			checkingUpdate = false;
		}
	}

	async function handleInstallUpdate() {
		if (!updateInfo || !updateInfo.download_url || updating) return;
		updating = true;
		updateError = null;
		updateProgress = { phase: 'Downloading', downloaded: 0, total: updateInfo.asset_size };
		try {
			await api.downloadAndInstallUpdate(updateInfo);
		} catch (e) {
			updateError = String(e);
			updating = false;
			updateProgress = null;
		}
	}

	function phaseLabel(phase: string): string {
		if (phase === 'Downloading') return $t('update.phaseDownloading');
		if (phase === 'Verifying') return $t('update.phaseVerifying');
		if (phase === 'Installing') return $t('update.phaseInstalling');
		if (phase === 'Done') return $t('update.phaseDone');
		return phase;
	}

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

	<section class="flex flex-col gap-2.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-3.5">
		<h2 class="font-display text-xs font-semibold uppercase tracking-[0.06em] text-[var(--color-ink-muted)]">
			{$t('update.sectionTitle')}
		</h2>

		<div class="flex items-center justify-between gap-3">
			<div class="flex min-w-0 flex-col gap-0.5">
				<span class="text-[11px] text-[var(--color-ink-muted)]">
					{$t('update.currentVersion')}
				</span>
				<div class="flex items-center gap-1.5">
					<span class="font-display text-[13.5px] font-semibold text-[var(--color-ink)]">
						{$t('app.name')}
					</span>
					<span class="rounded-full border border-[var(--color-border)] bg-[var(--color-subtle)] px-2 py-[1px] font-mono text-[11px] font-medium text-[var(--color-ink)]">
						v{appVersion?.version ?? updateInfo?.current_version ?? '—'}
					</span>
					{#if appVersion?.install_kind && appVersion.install_kind !== 'other'}
						<span class="rounded-full border border-[var(--color-border)] bg-[var(--color-surface)] px-1.5 py-[1px] font-mono text-[10px] text-[var(--color-ink-muted)]">
							{appVersion.install_kind}
						</span>
					{/if}
				</div>
			</div>

			<button
				type="button"
				disabled={checkingUpdate || updating}
				onclick={handleCheckUpdates}
				class="inline-flex h-[32px] shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-xs font-medium text-[var(--color-ink)] transition-all duration-150 hover:border-[var(--color-ink)] hover:bg-[var(--color-subtle)] active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40"
			>
				{#if checkingUpdate}
					<svg class="h-3.5 w-3.5 animate-spin" viewBox="0 0 16 16" fill="none" aria-hidden="true">
						<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-opacity="0.25" stroke-width="2" />
						<path d="M14 8a6 6 0 0 0-6-6" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
					</svg>
				{/if}
				<span>{$t('update.checkBtn')}</span>
			</button>
		</div>

		{#if checkingUpdate}
			<p class="font-mono text-[11px] text-[var(--color-ink-muted)]">
				{$t('update.checking')}
			</p>
		{:else if updateInfo && updateInfo.update_available}
			<div class="flex flex-col gap-2.5 rounded-[var(--radius-md)] border border-[var(--color-ink)] bg-[var(--color-subtle)] p-3">
				<div class="flex items-center justify-between gap-2">
					<span class="font-display text-[13px] font-semibold text-[var(--color-ink)]">
						{$t('update.availableTitle', { version: updateInfo.latest_version })}
					</span>
					{#if updateInfo.asset_size}
						<span class="shrink-0 font-mono text-[10.5px] text-[var(--color-ink-muted)]">
							{formatBytes(updateInfo.asset_size)}
						</span>
					{/if}
				</div>

				{#if updateInfo.release_notes.trim()}
					<p class="max-h-24 overflow-y-auto whitespace-pre-line font-mono text-[10.5px] leading-[15px] text-[var(--color-ink-muted)]">
						{updateInfo.release_notes.trim()}
					</p>
				{/if}

				{#if updating && updateProgress}
					{@const pct =
						updateProgress.phase === 'Done'
							? 100
							: updateProgress.total && updateProgress.total > 0
								? Math.min(100, Math.round((updateProgress.downloaded / updateProgress.total) * 100))
								: null}
					<div class="flex flex-col gap-1.5 rounded-[var(--radius-sm)] border border-[var(--color-border)] bg-[var(--color-surface)] p-2.5">
						<div class="flex items-center justify-between gap-2 text-[11px]">
							<span class="font-medium text-[var(--color-ink)]">
								{phaseLabel(updateProgress.phase)}
							</span>
							{#if pct !== null}
								<span class="shrink-0 font-mono text-[var(--color-ink)]">{pct}%</span>
							{/if}
						</div>
						<div class="h-1 w-full overflow-hidden rounded-full bg-[var(--color-border)]">
							<div
								class="relative h-full overflow-hidden rounded-full bg-[var(--color-accent)] transition-[width] duration-200 ease-out"
								style="width: {pct !== null ? pct : 100}%"
							>
								<div class="absolute inset-y-0 left-0 w-1/2 animate-[ng-shimmer_1.4s_ease-in-out_infinite] bg-gradient-to-r from-transparent via-[var(--color-on-accent)]/35 to-transparent"></div>
							</div>
						</div>
						{#if updateProgress.phase === 'Downloading' && updateProgress.downloaded > 0}
							<span class="font-mono text-[10px] text-[var(--color-ink-muted)]">
								{formatBytes(updateProgress.downloaded)}{updateProgress.total ? ` / ${formatBytes(updateProgress.total)}` : ''}
							</span>
						{/if}
					</div>
				{:else}
					<div class="flex flex-wrap items-center gap-2">
						{#if updateInfo.download_url}
							<button
								type="button"
								onclick={handleInstallUpdate}
								class="inline-flex h-[34px] flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-[var(--radius-md)] bg-[var(--color-accent)] px-3 text-xs font-medium text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.98]"
							>
								<svg class="h-3.5 w-3.5 shrink-0" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
									<path d="M8 2.5v7.5m-3-2.5L8 10.5l3-3M3.5 13h9" />
								</svg>
								<span>{$t('update.installBtn')}</span>
							</button>
						{:else}
							<p class="flex-1 text-[11px] text-[var(--color-ink-muted)]">
								{$t('update.noAsset')}
							</p>
						{/if}

						<button
							type="button"
							onclick={() => updateInfo && api.openExternal(updateInfo.release_url)}
							class="inline-flex h-[34px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-xs font-medium text-[var(--color-ink)] transition-all duration-150 hover:border-[var(--color-ink)] active:scale-[0.97]"
						>
							{$t('update.openRelease')}
						</button>
					</div>
				{/if}
			</div>
		{:else if checkedManually && updateInfo && !updateInfo.update_available && !updateError}
			<p transition:fade={{ duration: 150 }} class="font-mono text-[11px] text-[var(--color-ink-muted)]">
				{$t('update.upToDate')}
			</p>
		{/if}

		{#if updateError}
			<p
				transition:fade={{ duration: 150 }}
				class="rounded-[var(--radius-sm)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-2.5 py-2 text-[11px] leading-4 text-[var(--color-ink)]"
			>
				{updateError}
			</p>
		{/if}
	</section>
</div>
