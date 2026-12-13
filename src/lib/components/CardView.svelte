<script lang="ts">
	import { api, formatBytes, formatEta, type ProjectChoice } from '$lib/api';
	import { t } from '$lib/i18n';
	import type {
		BackupProgress,
		BackupReport,
		Card,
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

	// Safe delete dialog state
	let showDeleteModal = $state<boolean>(false);
	let deleteConfirmText = $state<string>('');
	let deletedCountMsg = $state<number | null>(null);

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
				return;
			}
			project = { new: { date: projectDate, name: projectName.trim() } };
		}

		try {
			await api.startBackup({
				card_id: selectedCard.id,
				destination_id: destinationId,
				project,
				eject_after: ejectAfter
			});
		} catch (e) {
			actionError = String(e);
		}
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
					class="inline-flex shrink-0 cursor-pointer items-center gap-2 whitespace-nowrap rounded-full border px-3 py-1.5 text-xs font-medium leading-4 transition-colors {isSelected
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
						<p class="font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
							{selectedCard.photo_count} {$t('cards.photos')} • {selectedCard.video_count} {$t('cards.videos')} • {formatBytes(selectedCard.media_bytes)}
						</p>
					</div>
					{#if isBusy}
						<StatusBadge
							status={badgeStatus(selectedCard.status)}
							label={$t(`status.${selectedCard.status}`)}
						/>
					{:else}
						<button
							type="button"
							disabled={selectedCard.status === 'Ejected'}
							onclick={() => (showPreview = true)}
							class="inline-flex h-[34px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 text-[13px] font-medium text-[var(--color-ink)] transition-colors hover:bg-[var(--color-subtle)] disabled:pointer-events-none disabled:opacity-40"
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
					<div class="flex flex-col gap-2.5 rounded-[var(--radius-md)] bg-[var(--color-subtle)] p-3.5">
						<div class="flex items-center justify-between">
							<span class="text-[13px] font-semibold leading-[18px] text-[var(--color-ink)]">
								{$t(`progress.${activeProgress.phase}`)}
							</span>
							<span class="font-mono text-[13px] font-medium leading-[18px] text-[var(--color-ink)]">
								{pct}%
							</span>
						</div>
						<div class="h-1 w-full overflow-hidden rounded-full bg-[var(--color-border)]">
							<div
								class="h-full rounded-full bg-[var(--color-accent)] transition-all duration-150"
								style="width: {pct}%"
							></div>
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
							class="mt-0.5 inline-flex h-[34px] w-full cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-surface)] text-xs font-medium text-[var(--color-ink)] transition-colors hover:bg-[var(--color-subtle)]"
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
							{:else}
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
							{/if}
						</div>

						<label class="inline-flex cursor-pointer items-center gap-2 text-[13px] leading-[18px] text-[var(--color-ink)]">
							<input type="checkbox" bind:checked={ejectAfter} />
							<span>{$t('cards.ejectAfter')}</span>
						</label>

						{#if actionError || errorBanner}
							<p class="rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2 text-xs text-[var(--color-ink)]">
								{actionError ?? errorBanner}
							</p>
						{/if}

						<div class="grid grid-cols-[1fr_96px] gap-2 pt-0.5">
							<button
								type="button"
								disabled={!destinationId ||
									selectedCard.status === 'Ejected' ||
									(projectMode === 'existing' && !selectedExistingPath)}
								onclick={handleStartBackup}
								class="inline-flex h-10 cursor-pointer items-center justify-center rounded-[var(--radius-md)] bg-[var(--color-accent)] px-4 text-[13px] font-medium tracking-[-0.01em] text-[var(--color-on-accent)] transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
							>
								{$t('cards.backupBtn')}
							</button>
							{#if selectedCard.status !== 'Ejected'}
								<button
									type="button"
									onclick={handleEject}
									class="inline-flex h-10 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3 text-[13px] font-medium tracking-[-0.01em] text-[var(--color-ink)] transition-colors hover:bg-[var(--color-subtle)]"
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
			{@const statTiles = [
				{ label: $t('result.copied'), value: activeReport.copied, danger: false },
				{ label: $t('result.skipped'), value: activeReport.skipped, danger: false },
				{ label: $t('result.renamed'), value: activeReport.renamed, danger: false },
				{ label: $t('result.failed'), value: activeReport.failed, danger: activeReport.failed > 0 }
			]}
			<section class="flex flex-col gap-3.5 rounded-[var(--radius-lg)] bg-[var(--color-surface)] p-4 {reportBorderClass}">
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
						class="inline-flex h-[34px] w-full cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-surface)] text-xs font-medium text-[var(--color-ink)] transition-colors hover:bg-[var(--color-subtle)]"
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

{#if showDeleteModal}
	<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-5" role="dialog" aria-modal="true">
		<div class="flex w-full max-w-[360px] flex-col gap-3 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-[18px]">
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
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] px-4 text-[13px] font-medium text-[var(--color-ink-muted)] transition-colors hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)]"
				>
					{$t('result.cancel')}
				</button>
				<button
					type="button"
					disabled={deleteConfirmText.trim() !== $t('result.deleteConfirmWord')}
					onclick={handleConfirmDelete}
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] bg-[var(--color-ink)] px-4 text-[13px] font-medium text-[var(--color-on-accent)] transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
				>
					{$t('result.confirmDelete')}
				</button>
			</div>
		</div>
	</div>
{/if}
