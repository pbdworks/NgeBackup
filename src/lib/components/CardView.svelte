<script lang="ts">
	import { cubicOut } from 'svelte/easing';
	import { fade, fly, scale, slide } from 'svelte/transition';
	import { api, formatBytes, formatEta, type ProjectChoice } from '$lib/api';
	import { t } from '$lib/i18n';
	import type {
		BackupProgress,
		BackupReport,
		Card,
		DuplicatePolicy,
		DuplicatePrecheck,
		ProjectEntry,
		Settings
	} from '$lib/types';
	import LogoMark from './LogoMark.svelte';
	import PreviewModal from './PreviewModal.svelte';
	import StatusBadge, { type MonochromeStatus } from './StatusBadge.svelte';

	let {
		cards,
		settings,
		progress,
		lastReport,
		errorBanner,
		onClearReport
	}: {
		cards: Card[];
		settings: Settings;
		progress: BackupProgress | null;
		lastReport: BackupReport | null;
		errorBanner: string | null;
		onClearReport: () => void;
	} = $props();

	let selectedCardId = $state<string | null>(null);
	let destinationId = $state<string>('');
	let projectMode = $state<'existing' | 'new'>('new');
	let existingProjects = $state<ProjectEntry[]>([]);
	let selectedExistingPath = $state<string>('');
	let projectDate = $state<string>(new Date().toISOString().slice(0, 10));
	let projectName = $state<string>('');
	let ejectAfter = $state<boolean>(true);
	let showPreview = $state<boolean>(false);
	let actionError = $state<string | null>(null);
	let startingBackup = $state<boolean>(false);
	let errorShakeKey = $state<number>(0);

	// Safe delete dialog state
	let showDeleteModal = $state<boolean>(false);
	let deleteConfirmText = $state<string>('');
	let deletedCountMsg = $state<number | null>(null);

	// Duplicate policy choice modal state
	let showDuplicateModal = $state<boolean>(false);
	let duplicatePrecheck = $state<DuplicatePrecheck | null>(null);
	let pendingBackupPayload = $state<{
		card_id: string;
		destination_id: string;
		project: ProjectChoice;
		eject_after: boolean;
	} | null>(null);

	const selectedCard = $derived(
		cards.find((c) => c.id === selectedCardId) ?? cards[0] ?? null
	);

	const sanitizedPreview = $derived.by(() => {
		const clean = projectName.replace(/[/\\:*?"<>|]/g, '-').trim();
		return clean ? `${projectDate}_${clean}` : `${projectDate}_...`;
	});

	const isBusy = $derived(
		selectedCard?.status === 'Running' || selectedCard?.status === 'Queued'
	);

	const activeProgress = $derived(
		progress && selectedCard && progress.card_id === selectedCard.id ? progress : null
	);

	const activeReport = $derived(
		lastReport && selectedCard && lastReport.card_id === selectedCard.id ? lastReport : null
	);

	$effect(() => {
		if (!selectedCardId && cards.length > 0) {
			selectedCardId = cards[0].id;
		}
	});

	$effect(() => {
		ejectAfter = settings.eject_after;
		if (!destinationId) {
			const preferred =
				settings.destinations.find(
					(d) => d.id === settings.last_destination_id && d.online
				) ?? settings.destinations.find((d) => d.online);
			if (preferred) {
				destinationId = preferred.id;
			}
		}
	});

	$effect(() => {
		if (!destinationId) {
			existingProjects = [];
			selectedExistingPath = '';
			return;
		}
		api.listProjects(destinationId)
			.then((list) => {
				existingProjects = list;
				if (list.length > 0 && !list.some((p) => p.path === selectedExistingPath)) {
					selectedExistingPath = list[0].path;
				}
			})
			.catch(() => {
				existingProjects = [];
			});
	});

	async function handleStartBackup() {
		if (!selectedCard || !destinationId) return;
		actionError = null;
		deletedCountMsg = null;
		onClearReport();

		let project: ProjectChoice;
		if (projectMode === 'existing') {
			if (!selectedExistingPath) return;
			project = { existing: selectedExistingPath };
		} else {
			if (!projectName.trim()) {
				actionError = $t('cards.projectNamePlaceholder');
				errorShakeKey++;
				return;
			}
			project = { new: { date: projectDate, name: projectName.trim() } };
		}

		const payload = {
			card_id: selectedCard.id,
			destination_id: destinationId,
			project,
			eject_after: ejectAfter
		};

		startingBackup = true;
		try {
			const precheck = await api.precheckBackup({
				card_id: payload.card_id,
				destination_id: payload.destination_id,
				project: payload.project
			});
			if (precheck.duplicate_count > 0) {
				duplicatePrecheck = precheck;
				pendingBackupPayload = payload;
				showDuplicateModal = true;
				return;
			}
			await api.startBackup({
				...payload,
				duplicate_policy: 'CopyAgain'
			});
		} catch (e) {
			actionError = String(e);
			errorShakeKey++;
		} finally {
			startingBackup = false;
		}
	}

	async function confirmDuplicatePolicy(policy: DuplicatePolicy) {
		if (!pendingBackupPayload) return;
		const payload = pendingBackupPayload;
		showDuplicateModal = false;
		duplicatePrecheck = null;
		pendingBackupPayload = null;
		startingBackup = true;
		actionError = null;
		try {
			await api.startBackup({
				...payload,
				duplicate_policy: policy
			});
		} catch (e) {
			actionError = String(e);
			errorShakeKey++;
		} finally {
			startingBackup = false;
		}
	}

	function cancelDuplicateModal() {
		showDuplicateModal = false;
		duplicatePrecheck = null;
		pendingBackupPayload = null;
	}

	function formatExistingProjects(projects: string[]): string {
		if (projects.length === 0) return '—';
		if (projects.length <= 2) return projects.join(', ');
		return `${projects.slice(0, 2).join(', ')} (+${projects.length - 2})`;
	}

	async function handleCancel() {
		await api.cancelBackup();
	}

	async function handleEject() {
		if (!selectedCard) return;
		actionError = null;
		try {
			await api.ejectCard(selectedCard.id);
		} catch (e) {
			actionError = String(e);
		}
	}

	async function handleConfirmDelete() {
		if (!activeReport) return;
		actionError = null;
		try {
			const count = await api.deleteVerified(activeReport.job_id, deleteConfirmText.trim());
			deletedCountMsg = count;
			showDeleteModal = false;
			deleteConfirmText = '';
		} catch (e) {
			actionError = String(e);
		}
	}

	function badgeStatus(status: Card['status']): MonochromeStatus {
		switch (status) {
			case 'Queued':
				return 'queued';
			case 'Running':
				return 'running';
			case 'Done':
				return 'done';
			case 'Failed':
				return 'failed';
			case 'Ejected':
				return 'ejected';
			default:
				return 'detected';
		}
	}

	function chipDotClass(status: Card['status']): string {
		if (status === 'Failed') {
			return 'border-2 border-[var(--color-ink)] bg-transparent';
		}
		if (status === 'Queued') {
			return 'bg-[var(--color-ink-muted)]';
		}
		return 'bg-[var(--color-ink)]';
	}
</script>

<div class="space-y-3.5">
	{#if cards.length === 0}
		<div class="flex min-h-[420px] flex-col items-center justify-center gap-3 rounded-[var(--radius-lg)] border border-dashed border-[var(--color-border)] bg-[var(--color-surface)] p-6 text-center">
			<LogoMark size="lg" tone="outline" />
			<p class="font-display text-[15px] font-medium leading-[22px] text-[var(--color-ink)]">
				{$t('cards.emptyTitle')}
			</p>
			<p class="max-w-[290px] text-xs leading-[18px] text-[var(--color-ink-muted)]">
				{$t('cards.emptyHint')}
			</p>
		</div>
	{:else}
		<div class="flex items-center gap-2 overflow-x-auto pb-0.5">
			{#each cards as card (card.id)}
				{@const isSelected = selectedCard?.id === card.id}
				<button
					type="button"
					onclick={() => (selectedCardId = card.id)}
					class="inline-flex shrink-0 cursor-pointer items-center gap-2 whitespace-nowrap rounded-full border px-3 py-1.5 text-xs font-medium leading-4 transition-all duration-150 active:scale-[0.97] {isSelected
						? 'border-[var(--color-ink)] bg-[var(--color-surface)] text-[var(--color-ink)]'
						: 'border-[var(--color-border)] bg-[var(--color-subtle)] text-[var(--color-ink)] hover:border-[var(--color-ink-muted)]'}"
				>
					<span class="h-[7px] w-[7px] shrink-0 rounded-full {chipDotClass(card.status)}"></span>
					<span>{card.label} · {$t(`status.${card.status}`)}</span>
				</button>
			{/each}
		</div>

		{#if selectedCard}
			<section class="flex flex-col gap-3.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-4">
				<div class="flex items-center justify-between gap-3">
					<div class="flex min-w-0 flex-col gap-0.5">
						<h3 class="truncate font-display text-[18px] font-bold leading-6 tracking-[-0.02em] text-[var(--color-ink)]">
							{selectedCard.label}
						</h3>
						{#if selectedCard.scanning}
							<p class="inline-flex items-center gap-1.5 font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
								<span class="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-[var(--color-ink)]"></span>
								<span>{$t('cards.scanningMedia')}</span>
							</p>
						{:else}
							<p class="font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
								{selectedCard.photo_count} {$t('cards.photos')} • {selectedCard.video_count} {$t('cards.videos')} • {formatBytes(selectedCard.media_bytes)}
							</p>
						{/if}
					</div>
					{#if isBusy}
						<StatusBadge
							status={badgeStatus(selectedCard.status)}
							label={$t(`status.${selectedCard.status}`)}
						/>
					{:else}
						<button
							type="button"
							disabled={selectedCard.status === 'Ejected' || Boolean(selectedCard.scanning)}
							onclick={() => (showPreview = true)}
							class="inline-flex h-[34px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 text-[13px] font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40"
						>
							{$t('cards.previewBtn')}
						</button>
					{/if}
				</div>

				{#if activeProgress && isBusy}
					{@const pct =
						activeProgress.bytes_total > 0
							? Math.min(100, Math.round((activeProgress.bytes_done / activeProgress.bytes_total) * 100))
							: 0}
					<div
						in:fly={{ y: 10, duration: 220, easing: cubicOut }}
						class="flex flex-col gap-2.5 rounded-[var(--radius-md)] bg-[var(--color-subtle)] p-3.5"
					>
						<div class="flex items-center justify-between">
							<span class="inline-flex items-center gap-1.5 text-[13px] font-semibold leading-[18px] text-[var(--color-ink)]">
								<span class="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-[var(--color-ink)]"></span>
								<span>{$t(`progress.${activeProgress.phase}`)}</span>
							</span>
							<span class="font-mono text-[13px] font-medium leading-[18px] text-[var(--color-ink)]">
								{pct}%
							</span>
						</div>
						<div class="h-1 w-full overflow-hidden rounded-full bg-[var(--color-border)]">
							<div
								class="relative h-full overflow-hidden rounded-full bg-[var(--color-accent)] transition-[width] duration-200 ease-out"
								style="width: {pct}%"
							>
								<div class="absolute inset-y-0 left-0 w-1/2 animate-[ng-shimmer_1.4s_ease-in-out_infinite] bg-gradient-to-r from-transparent via-[var(--color-on-accent)]/35 to-transparent"></div>
							</div>
						</div>
						<div class="flex items-center justify-between gap-2 font-mono text-[11px] leading-4">
							<span class="truncate text-[var(--color-ink)]">{activeProgress.current_file || '—'}</span>
							<span class="shrink-0 text-[var(--color-ink-muted)]">
								{activeProgress.files_done}/{activeProgress.files_total} {$t('progress.files')}
							</span>
						</div>
						<div class="flex items-center justify-between font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
							<span>{(activeProgress.speed_bps / (1024 * 1024)).toFixed(1)} MB/s</span>
							<span>{$t('progress.eta')}: {formatEta(activeProgress.eta_secs)}</span>
						</div>
						<button
							type="button"
							onclick={handleCancel}
							class="mt-0.5 inline-flex h-[34px] w-full cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-surface)] text-xs font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.98]"
						>
							{$t('progress.cancel')}
						</button>
					</div>
				{:else}
					<div class="h-px w-full bg-[var(--color-border)]"></div>

					<div class="flex flex-col gap-3.5">
						<div class="flex flex-col gap-1.5">
							<label class="text-xs font-medium leading-4 text-[var(--color-ink)]" for="dest-select">
								{$t('cards.destination')}
							</label>
							{#if settings.destinations.length === 0}
								<p class="rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2 text-xs text-[var(--color-ink)]">
									{$t('cards.noDestination')}
								</p>
							{:else}
								<select
									id="dest-select"
									bind:value={destinationId}
									class="h-9 w-full rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] text-[var(--color-ink)]"
								>
									{#each settings.destinations as dest (dest.id)}
										<option value={dest.id} disabled={!dest.online}>
											{dest.name}{dest.online ? '' : ` (${$t('cards.offline')})`}
										</option>
									{/each}
								</select>
							{/if}
						</div>

						<div class="flex flex-col gap-2">
							<span class="text-xs font-medium leading-4 text-[var(--color-ink)]">
								{$t('cards.projectMode')}
							</span>
							<div class="flex items-center gap-4 text-[13px]">
								<label class="inline-flex cursor-pointer items-center gap-2">
									<input type="radio" bind:group={projectMode} value="new" />
									<span>{$t('cards.newProject')}</span>
								</label>
								<label class="inline-flex cursor-pointer items-center gap-2">
									<input type="radio" bind:group={projectMode} value="existing" />
									<span>{$t('cards.existingProject')}</span>
								</label>
							</div>

							{#if projectMode === 'existing'}
								<div transition:slide={{ duration: 180, easing: cubicOut }}>
									{#if existingProjects.length === 0}
										<p class="text-[11px] text-[var(--color-ink-muted)]">
											{$t('cards.noProjects')}
										</p>
									{:else}
										<select
											bind:value={selectedExistingPath}
											class="h-9 w-full rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 font-mono text-xs text-[var(--color-ink)]"
										>
											{#each existingProjects as proj (proj.path)}
												<option value={proj.path}>{proj.folder_name}</option>
											{/each}
										</select>
									{/if}
								</div>
							{:else}
								<div transition:slide={{ duration: 180, easing: cubicOut }} class="flex flex-col gap-2">
									<div class="grid grid-cols-[136px_1fr] gap-2">
										<input
											type="date"
											bind:value={projectDate}
											aria-label={$t('cards.projectDate')}
											class="h-9 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-2.5 font-mono text-xs text-[var(--color-ink)]"
										/>
										<input
											type="text"
											bind:value={projectName}
											placeholder={$t('cards.projectNamePlaceholder')}
											aria-label={$t('cards.projectName')}
											class="h-9 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)]"
										/>
									</div>
									<div class="flex items-center gap-1.5 rounded-[var(--radius-md)] bg-[var(--color-subtle)] px-2.5 py-2 text-[11px] leading-4">
										<span class="shrink-0 text-[var(--color-ink-muted)]">{$t('cards.folderPreview')}</span>
										<span class="truncate font-mono text-[var(--color-ink)]">{sanitizedPreview}</span>
									</div>
								</div>
							{/if}
						</div>

						<label class="inline-flex cursor-pointer items-center gap-2 text-[13px] leading-[18px] text-[var(--color-ink)]">
							<input type="checkbox" bind:checked={ejectAfter} />
							<span>{$t('cards.ejectAfter')}</span>
						</label>

						{#if actionError || errorBanner}
							{#key errorShakeKey}
								<p class="animate-[ng-shake_260ms_ease-in-out] rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2 text-xs text-[var(--color-ink)]">
									{actionError ?? errorBanner}
								</p>
							{/key}
						{/if}

						<div class="grid grid-cols-[1fr_96px] gap-2 pt-0.5">
							<button
								type="button"
								disabled={!destinationId ||
									selectedCard.status === 'Ejected' ||
									startingBackup ||
									(projectMode === 'existing' && !selectedExistingPath)}
								onclick={handleStartBackup}
								class="group inline-flex h-10 cursor-pointer items-center justify-center gap-2 rounded-[var(--radius-md)] bg-[var(--color-accent)] px-4 text-[13px] font-medium tracking-[-0.01em] text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40"
							>
								{#if startingBackup}
									<svg class="h-3.5 w-3.5 animate-spin" viewBox="0 0 16 16" fill="none" aria-hidden="true">
										<circle cx="8" cy="8" r="6" stroke="currentColor" stroke-opacity="0.25" stroke-width="2" />
										<path d="M14 8a6 6 0 0 0-6-6" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
									</svg>
								{:else}
									<svg
										class="h-3.5 w-3.5 transition-transform duration-150 group-hover:translate-y-[1.5px]"
										viewBox="0 0 16 16"
										fill="none"
										stroke="currentColor"
										stroke-width="1.6"
										stroke-linecap="round"
										stroke-linejoin="round"
										aria-hidden="true"
									>
										<path d="M8 2.5v7.5m-3-2.5L8 10.5l3-3M3.5 13h9" />
									</svg>
								{/if}
								<span>{$t('cards.backupBtn')}</span>
							</button>
							{#if selectedCard.status !== 'Ejected'}
								<button
									type="button"
									onclick={handleEject}
									class="inline-flex h-10 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] font-medium tracking-[-0.01em] text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.97]"
								>
									{$t('cards.ejectBtn')}
								</button>
							{/if}
						</div>
					</div>
				{/if}
			</section>
		{/if}

		{#if activeReport}
			{@const reportStatus: MonochromeStatus = activeReport.cancelled
				? 'queued'
				: activeReport.failed > 0 || !activeReport.all_verified
					? 'failed'
					: 'done'}
			{@const reportBorderClass =
				activeReport.failed > 0
					? 'border-[1.5px] border-dashed border-[var(--color-ink)]'
					: activeReport.all_verified
						? 'border border-[var(--color-ink)]'
						: 'border border-[var(--color-border)]'}
			{@const movedCount = activeReport.moved ?? 0}
			{@const statTiles = [
				movedCount > 0 && activeReport.copied === 0
					? { label: $t('result.moved'), value: movedCount, danger: false }
					: { label: $t('result.copied'), value: activeReport.copied, danger: false },
				{ label: $t('result.skipped'), value: activeReport.skipped, danger: false },
				movedCount > 0 && activeReport.copied > 0
					? { label: $t('result.moved'), value: movedCount, danger: false }
					: { label: $t('result.renamed'), value: activeReport.renamed, danger: false },
				{ label: $t('result.failed'), value: activeReport.failed, danger: activeReport.failed > 0 }
			]}
			<section
				in:fly={{ y: 14, duration: 240, easing: cubicOut }}
				out:fade={{ duration: 140 }}
				class="flex flex-col gap-3.5 rounded-[var(--radius-lg)] bg-[var(--color-surface)] p-4 {reportBorderClass}"
			>
				<div class="flex items-start justify-between gap-2.5">
					<div class="flex min-w-0 flex-col gap-1">
						<h4 class="font-display text-base font-bold leading-[22px] text-[var(--color-ink)]">
							{activeReport.cancelled
								? $t('result.titleCancelled')
								: activeReport.all_verified
									? $t('result.titleSuccess')
									: $t('result.titleFailed')}
						</h4>
						<span class="truncate font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
							{activeReport.project_path}
						</span>
					</div>
					<StatusBadge
						status={reportStatus}
						label={activeReport.cancelled
							? $t('history.statusCancelled')
							: activeReport.all_verified
								? $t('history.statusDone')
								: $t('history.statusFailed')}
					/>
				</div>

				<div class="grid grid-cols-2 gap-2">
					{#each statTiles as tile}
						<div
							class="flex flex-col gap-0.5 rounded-[var(--radius-md)] px-3 py-2.5 {tile.danger
								? 'border-[1.5px] border-dashed border-[var(--color-ink)] bg-[var(--color-surface)]'
								: 'border border-[var(--color-border)] bg-[var(--color-subtle)]'}"
						>
							<span
								class="text-[11px] leading-4 {tile.danger
									? 'font-semibold text-[var(--color-ink)]'
									: 'text-[var(--color-ink-muted)]'}"
							>
								{tile.label}
							</span>
							<strong class="font-display text-[18px] font-semibold leading-6 tracking-[-0.02em] text-[var(--color-ink)]">
								{tile.value}
							</strong>
						</div>
					{/each}
				</div>

				<p class="text-xs leading-4 text-[var(--color-ink-muted)]">
					{selectedCard?.status === 'Ejected' ? $t('result.ejected') : $t('result.notEjected')}
				</p>

				{#if activeReport.copied === 0 && (activeReport.moved ?? 0) === 0 && activeReport.renamed === 0 && activeReport.skipped > 0}
					<p class="rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-subtle)] px-3 py-2 text-xs leading-[18px] text-[var(--color-ink-muted)]">
						{$t('result.allSkippedNotice')}
					</p>
				{/if}

				{#if activeReport.failed > 0}
					<div class="flex flex-col gap-1 rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2.5">
						<p class="text-[11px] font-semibold leading-4 text-[var(--color-ink)]">
							{$t('result.failedFiles')}
						</p>
						<ul class="max-h-24 space-y-0.5 overflow-y-auto font-mono text-[10px] leading-[14px] text-[var(--color-ink)]">
							{#each activeReport.files.filter((f) => typeof f.outcome === 'object') as f}
								<li class="truncate">{f.src}</li>
							{/each}
						</ul>
					</div>
				{/if}

				{#if deletedCountMsg !== null}
					<p class="rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-subtle)] px-3 py-2 text-xs text-[var(--color-ink)]">
						{$t('result.deletedNotice', { count: deletedCountMsg })}
					</p>
				{:else if activeReport.all_verified && activeReport.failed === 0 && selectedCard && selectedCard.status !== 'Ejected'}
					<button
						type="button"
						onclick={() => {
							deleteConfirmText = '';
							showDeleteModal = true;
						}}
						class="inline-flex h-[34px] w-full cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-surface)] text-xs font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.98]"
					>
						{$t('result.deleteBtn')}
					</button>
				{/if}
			</section>
		{/if}
	{/if}
</div>

{#if showPreview && selectedCard}
	<PreviewModal card={selectedCard} onClose={() => (showPreview = false)} />
{/if}

{#if showDuplicateModal && duplicatePrecheck}
	<div
		transition:fade={{ duration: 150 }}
		class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-5"
		role="dialog"
		aria-modal="true"
	>
		<div
			transition:scale={{ start: 0.95, duration: 180, easing: cubicOut }}
			class="flex w-full max-w-[380px] flex-col gap-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-[18px]"
		>
			<h3 class="font-display text-[15px] font-bold leading-5 text-[var(--color-ink)]">
				{$t('duplicateModal.title')}
			</h3>
			<p class="text-xs leading-[18px] text-[var(--color-ink-muted)]">
				{$t('duplicateModal.desc', {
					count: duplicatePrecheck.duplicate_count,
					total: duplicatePrecheck.total_files,
					projects: formatExistingProjects(duplicatePrecheck.existing_projects)
				})}
			</p>

			<div class="flex flex-col gap-2 pt-0.5">
				<button
					type="button"
					onclick={() => confirmDuplicatePolicy('CopyAgain')}
					class="flex w-full cursor-pointer flex-col items-start gap-0.5 rounded-[var(--radius-md)] bg-[var(--color-accent)] px-3.5 py-2.5 text-left text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.98]"
				>
					<span class="text-[12.5px] font-semibold leading-4">{$t('duplicateModal.copyAgain')}</span>
					<span class="text-[11px] leading-4 opacity-80">{$t('duplicateModal.copyAgainHint')}</span>
				</button>

				<button
					type="button"
					onclick={() => confirmDuplicatePolicy('MoveExisting')}
					class="flex w-full cursor-pointer flex-col items-start gap-0.5 rounded-[var(--radius-md)] border border-[var(--color-ink)] bg-[var(--color-surface)] px-3.5 py-2.5 text-left text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.98]"
				>
					<span class="text-[12.5px] font-semibold leading-4">{$t('duplicateModal.moveExisting')}</span>
					<span class="text-[11px] leading-4 text-[var(--color-ink-muted)]">{$t('duplicateModal.moveExistingHint')}</span>
				</button>

				<button
					type="button"
					onclick={() => confirmDuplicatePolicy('Skip')}
					class="flex w-full cursor-pointer flex-col items-start gap-0.5 rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-subtle)] px-3.5 py-2.5 text-left text-[var(--color-ink)] transition-all duration-150 hover:border-[var(--color-ink-muted)] active:scale-[0.98]"
				>
					<span class="text-[12.5px] font-semibold leading-4">{$t('duplicateModal.skip')}</span>
					<span class="text-[11px] leading-4 text-[var(--color-ink-muted)]">{$t('duplicateModal.skipHint')}</span>
				</button>
			</div>

			<div class="mt-0.5 flex justify-end">
				<button
					type="button"
					onclick={cancelDuplicateModal}
					class="inline-flex h-[32px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] px-3.5 text-xs font-medium text-[var(--color-ink-muted)] transition-all duration-150 hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)] active:scale-[0.97]"
				>
					{$t('duplicateModal.cancel')}
				</button>
			</div>
		</div>
	</div>
{/if}

{#if showDeleteModal}
	<div
		transition:fade={{ duration: 150 }}
		class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-5"
		role="dialog"
		aria-modal="true"
	>
		<div
			transition:scale={{ start: 0.95, duration: 180, easing: cubicOut }}
			class="flex w-full max-w-[360px] flex-col gap-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-[18px]"
		>
			<h3 class="font-display text-[15px] font-bold leading-5 text-[var(--color-ink)]">
				{$t('result.deleteModalTitle')}
			</h3>
			<p class="text-xs leading-[18px] text-[var(--color-ink-muted)]">
				{$t('result.deleteModalDesc')}
			</p>
			<input
				type="text"
				bind:value={deleteConfirmText}
				placeholder={$t('result.deletePlaceholder')}
				class="h-9 w-full rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 font-mono text-xs text-[var(--color-ink)] placeholder:text-[var(--color-ink-muted)]"
			/>
			<div class="mt-1 flex justify-end gap-2">
				<button
					type="button"
					onclick={() => (showDeleteModal = false)}
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] px-4 text-[13px] font-medium text-[var(--color-ink-muted)] transition-all duration-150 hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)] active:scale-[0.97]"
				>
					{$t('result.cancel')}
				</button>
				<button
					type="button"
					disabled={deleteConfirmText.trim() !== $t('result.deleteConfirmWord')}
					onclick={handleConfirmDelete}
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] bg-[var(--color-ink)] px-4 text-[13px] font-medium text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40"
				>
					{$t('result.confirmDelete')}
				</button>
			</div>
		</div>
	</div>
{/if}
