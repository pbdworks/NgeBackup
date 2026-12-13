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
	import PreviewModal from './PreviewModal.svelte';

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

	function statusColor(status: Card['status']): string {
		switch (status) {
			case 'Running':
				return 'bg-blue-100 text-blue-700 dark:bg-blue-900/50 dark:text-blue-300';
			case 'Queued':
				return 'bg-amber-100 text-amber-700 dark:bg-amber-900/50 dark:text-amber-300';
			case 'Done':
			case 'Ejected':
				return 'bg-emerald-100 text-emerald-700 dark:bg-emerald-900/50 dark:text-emerald-300';
			case 'Failed':
				return 'bg-red-100 text-red-700 dark:bg-red-900/50 dark:text-red-300';
			default:
				return 'bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-300';
		}
	}
</script>

<div class="space-y-3">
	{#if cards.length === 0}
		<div class="rounded-xl border border-dashed border-slate-300 bg-white p-8 text-center dark:border-slate-700 dark:bg-slate-900">
			<p class="text-sm font-medium">{$t('cards.emptyTitle')}</p>
			<p class="mt-1 text-xs text-slate-500 dark:text-slate-400">{$t('cards.emptyHint')}</p>
		</div>
	{:else}
		<div class="flex gap-1.5 overflow-x-auto pb-1">
			{#each cards as card (card.id)}
				<button
					type="button"
					onclick={() => (selectedCardId = card.id)}
					class="flex shrink-0 items-center gap-2 rounded-lg border px-2.5 py-1.5 text-xs transition {selectedCard?.id === card.id
						? 'border-blue-600 bg-blue-50/70 dark:border-blue-500 dark:bg-blue-950/40'
						: 'border-slate-200 bg-white hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800/70'}"
				>
					<span class="font-medium">{card.label}</span>
					<span class="rounded px-1.5 py-0.5 text-[10px] font-medium {statusColor(card.status)}">
						{$t(`status.${card.status}`)}
					</span>
				</button>
			{/each}
		</div>

		{#if selectedCard}
			<div class="rounded-xl border border-slate-200 bg-white p-3.5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
				<div class="flex items-start justify-between gap-2">
					<div>
						<h3 class="text-sm font-semibold">{selectedCard.label}</h3>
						<p class="text-[11px] text-slate-500 dark:text-slate-400">
							{selectedCard.photo_count} {$t('cards.photos')} • {selectedCard.video_count} {$t('cards.videos')} • {formatBytes(selectedCard.media_bytes)}
						</p>
					</div>
					<button
						type="button"
						disabled={selectedCard.status === 'Ejected'}
						onclick={() => (showPreview = true)}
						class="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium hover:bg-slate-100 disabled:opacity-40 dark:border-slate-700 dark:hover:bg-slate-800"
					>
						{$t('cards.previewBtn')}
					</button>
				</div>

				{#if activeProgress && isBusy}
					{@const pct =
						activeProgress.bytes_total > 0
							? Math.min(100, Math.round((activeProgress.bytes_done / activeProgress.bytes_total) * 100))
							: 0}
					<div class="mt-4 space-y-2 rounded-lg bg-slate-50 p-3 dark:bg-slate-800/60">
						<div class="flex items-center justify-between text-xs">
							<span class="font-medium">{$t(`progress.${activeProgress.phase}`)}</span>
							<span class="font-mono text-[11px]">{pct}%</span>
						</div>
						<div class="h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700">
							<div
								class="h-full bg-blue-600 transition-all duration-150"
								style="width: {pct}%"
							></div>
						</div>
						<div class="flex items-center justify-between text-[11px] text-slate-500 dark:text-slate-400">
							<span class="truncate">{activeProgress.current_file || '—'}</span>
							<span class="shrink-0">
								{activeProgress.files_done}/{activeProgress.files_total} {$t('progress.files')}
							</span>
						</div>
						<div class="flex items-center justify-between text-[11px] text-slate-500 dark:text-slate-400">
							<span>{(activeProgress.speed_bps / (1024 * 1024)).toFixed(1)} MB/s</span>
							<span>{$t('progress.eta')}: {formatEta(activeProgress.eta_secs)}</span>
						</div>
						<button
							type="button"
							onclick={handleCancel}
							class="mt-1 w-full rounded-md border border-red-300 py-1.5 text-xs font-medium text-red-600 hover:bg-red-50 dark:border-red-800 dark:text-red-400 dark:hover:bg-red-950/50"
						>
							{$t('progress.cancel')}
						</button>
					</div>
				{:else}
					<div class="mt-3.5 space-y-3">
						<div>
							<label class="mb-1 block text-xs font-medium" for="dest-select">
								{$t('cards.destination')}
							</label>
							{#if settings.destinations.length === 0}
								<p class="rounded-md border border-amber-300 bg-amber-50 px-2.5 py-2 text-xs text-amber-800 dark:border-amber-800 dark:bg-amber-950/40 dark:text-amber-300">
									{$t('cards.noDestination')}
								</p>
							{:else}
								<select
									id="dest-select"
									bind:value={destinationId}
									class="w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
								>
									{#each settings.destinations as dest (dest.id)}
										<option value={dest.id} disabled={!dest.online}>
											{dest.name}{dest.online ? '' : ` (${$t('cards.offline')})`}
										</option>
									{/each}
								</select>
							{/if}
						</div>

						<div class="space-y-2">
							<span class="block text-xs font-medium">{$t('cards.projectMode')}</span>
							<div class="flex gap-3 text-xs">
								<label class="flex items-center gap-1.5">
									<input type="radio" bind:group={projectMode} value="new" />
									{$t('cards.newProject')}
								</label>
								<label class="flex items-center gap-1.5">
									<input type="radio" bind:group={projectMode} value="existing" />
									{$t('cards.existingProject')}
								</label>
							</div>

							{#if projectMode === 'existing'}
								{#if existingProjects.length === 0}
									<p class="text-[11px] text-slate-500 dark:text-slate-400">
										{$t('cards.noProjects')}
									</p>
								{:else}
									<select
										bind:value={selectedExistingPath}
										class="w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
									>
										{#each existingProjects as proj (proj.path)}
											<option value={proj.path}>{proj.folder_name}</option>
										{/each}
									</select>
								{/if}
							{:else}
								<div class="grid grid-cols-5 gap-2">
									<input
										type="date"
										bind:value={projectDate}
										aria-label={$t('cards.projectDate')}
										class="col-span-2 rounded-md border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
									/>
									<input
										type="text"
										bind:value={projectName}
										placeholder={$t('cards.projectNamePlaceholder')}
										aria-label={$t('cards.projectName')}
										class="col-span-3 rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
									/>
								</div>
								<p class="truncate text-[11px] text-slate-500 dark:text-slate-400">
									{$t('cards.folderPreview')} <span class="font-mono">{sanitizedPreview}</span>
								</p>
							{/if}
						</div>

						<label class="flex items-center gap-2 text-xs">
							<input type="checkbox" bind:checked={ejectAfter} class="rounded" />
							<span>{$t('cards.ejectAfter')}</span>
						</label>

						{#if actionError || errorBanner}
							<p class="rounded-md bg-red-50 px-2.5 py-1.5 text-xs text-red-600 dark:bg-red-950/50 dark:text-red-400">
								{actionError ?? errorBanner}
							</p>
						{/if}

						<div class="flex gap-2">
							<button
								type="button"
								disabled={!destinationId ||
									selectedCard.status === 'Ejected' ||
									(projectMode === 'existing' && !selectedExistingPath)}
								onclick={handleStartBackup}
								class="flex-1 rounded-lg bg-blue-600 py-2 text-xs font-semibold text-white transition hover:bg-blue-700 disabled:opacity-40"
							>
								{$t('cards.backupBtn')}
							</button>
							{#if selectedCard.status !== 'Ejected'}
								<button
									type="button"
									onclick={handleEject}
									class="rounded-lg border border-slate-300 px-3 py-2 text-xs font-medium hover:bg-slate-100 dark:border-slate-700 dark:hover:bg-slate-800"
								>
									{$t('cards.ejectBtn')}
								</button>
							{/if}
						</div>
					</div>
				{/if}
			</div>
		{/if}

		{#if activeReport}
			<div class="rounded-xl border border-slate-200 bg-white p-3.5 text-xs shadow-xs dark:border-slate-800 dark:bg-slate-900">
				<h4 class="font-semibold">
					{activeReport.cancelled
						? $t('result.titleCancelled')
						: activeReport.all_verified
							? $t('result.titleSuccess')
							: $t('result.titleFailed')}
				</h4>
				<div class="mt-2 grid grid-cols-2 gap-1.5 text-[11px]">
					<div class="rounded bg-slate-50 px-2 py-1 dark:bg-slate-800">
						{$t('result.copied')}: <strong>{activeReport.copied}</strong>
					</div>
					<div class="rounded bg-slate-50 px-2 py-1 dark:bg-slate-800">
						{$t('result.skipped')}: <strong>{activeReport.skipped}</strong>
					</div>
					<div class="rounded bg-slate-50 px-2 py-1 dark:bg-slate-800">
						{$t('result.renamed')}: <strong>{activeReport.renamed}</strong>
					</div>
					<div class="rounded bg-slate-50 px-2 py-1 dark:bg-slate-800">
						{$t('result.failed')}: <strong>{activeReport.failed}</strong>
					</div>
				</div>

				<p class="mt-2 text-[11px] text-slate-500 dark:text-slate-400">
					{selectedCard?.status === 'Ejected' ? $t('result.ejected') : $t('result.notEjected')}
				</p>

				{#if activeReport.failed > 0}
					<div class="mt-2 space-y-1">
						<p class="font-medium text-red-600 dark:text-red-400">{$t('result.failedFiles')}:</p>
						<ul class="max-h-24 space-y-0.5 overflow-y-auto text-[11px] text-red-600 dark:text-red-400">
							{#each activeReport.files.filter((f) => typeof f.outcome === 'object') as f}
								<li class="truncate">{f.src}</li>
							{/each}
						</ul>
					</div>
				{/if}

				{#if deletedCountMsg !== null}
					<p class="mt-2 rounded bg-emerald-50 px-2 py-1 text-[11px] text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300">
						{$t('result.deletedNotice', { count: deletedCountMsg })}
					</p>
				{:else if activeReport.all_verified && activeReport.failed === 0 && selectedCard && selectedCard.status !== 'Ejected'}
					<button
						type="button"
						onclick={() => {
							deleteConfirmText = '';
							showDeleteModal = true;
						}}
						class="mt-2.5 w-full rounded-md border border-red-300 py-1.5 text-xs font-medium text-red-600 hover:bg-red-50 dark:border-red-800 dark:text-red-400 dark:hover:bg-red-950/40"
					>
						{$t('result.deleteBtn')}
					</button>
				{/if}
			</div>
		{/if}
	{/if}
</div>

{#if showPreview && selectedCard}
	<PreviewModal card={selectedCard} onClose={() => (showPreview = false)} />
{/if}

{#if showDeleteModal}
	<div class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" role="dialog" aria-modal="true">
		<div class="w-full max-w-sm rounded-xl bg-white p-4 shadow-xl dark:bg-slate-900">
			<h3 class="text-sm font-semibold text-red-600 dark:text-red-400">
				{$t('result.deleteModalTitle')}
			</h3>
			<p class="mt-1.5 text-xs text-slate-600 dark:text-slate-300">
				{$t('result.deleteModalDesc')}
			</p>
			<input
				type="text"
				bind:value={deleteConfirmText}
				placeholder={$t('result.deletePlaceholder')}
				class="mt-3 w-full rounded-md border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-800"
			/>
			<div class="mt-3 flex justify-end gap-2">
				<button
					type="button"
					onclick={() => (showDeleteModal = false)}
					class="rounded-md px-3 py-1.5 text-xs hover:bg-slate-100 dark:hover:bg-slate-800"
				>
					{$t('result.cancel')}
				</button>
				<button
					type="button"
					disabled={deleteConfirmText.trim() !== $t('result.deleteConfirmWord')}
					onclick={handleConfirmDelete}
					class="rounded-md bg-red-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-red-700 disabled:opacity-40"
				>
					{$t('result.confirmDelete')}
				</button>
			</div>
		</div>
	</div>
{/if}
