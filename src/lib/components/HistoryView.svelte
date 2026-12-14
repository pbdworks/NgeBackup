<script lang="ts">
	import { cubicOut } from 'svelte/easing';
	import { fade, scale, slide } from 'svelte/transition';
	import { api, formatBytes } from '$lib/api';
	import { t } from '$lib/i18n';
	import type { BackupHistoryRow } from '$lib/types';
	import StatusBadge, { type MonochromeStatus } from './StatusBadge.svelte';

	let {
		history,
		onHistoryChange
	}: {
		history: BackupHistoryRow[];
		onHistoryChange?: (next: BackupHistoryRow[]) => void;
	} = $props();

	let openingId = $state<string | null>(null);
	let openErrorId = $state<string | null>(null);
	let errorTimer: ReturnType<typeof setTimeout> | null = null;
	let deletingId = $state<string | null>(null);
	let clearingAll = $state(false);
	let showClearModal = $state(false);

	function formatDate(iso: string): string {
		const d = new Date(iso);
		return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
	}

	function projectDisplayName(projectPath: string): string {
		const clean = projectPath.replace(/[\\/]+$/, '');
		const base = clean.split(/[\\/]/).pop() || clean;
		const stripped = base.replace(/^\d{4}-\d{2}-\d{2}_/, '');
		return stripped || base;
	}

	function formatDuration(startedAt: string, finishedAt: string): string {
		const start = Date.parse(startedAt);
		const end = Date.parse(finishedAt);
		if (!Number.isFinite(start) || !Number.isFinite(end) || end < start) {
			return '—';
		}
		const diffMs = end - start;
		if (diffMs < 1000) return '< 1s';
		const totalSec = Math.round(diffMs / 1000);
		const h = Math.floor(totalSec / 3600);
		const m = Math.floor((totalSec % 3600) / 60);
		const s = totalSec % 60;
		if (h > 0) return `${h}h ${m}m ${s}s`;
		if (m > 0) return `${m}m ${s}s`;
		return `${s}s`;
	}

	async function handleOpenFolder(row: BackupHistoryRow) {
		openingId = row.id;
		if (openErrorId === row.id) openErrorId = null;
		try {
			await api.openExternal(row.project_path);
		} catch {
			openErrorId = row.id;
			if (errorTimer) clearTimeout(errorTimer);
			errorTimer = setTimeout(() => {
				if (openErrorId === row.id) openErrorId = null;
			}, 3500);
		} finally {
			openingId = null;
		}
	}

	async function handleDeleteItem(id: string) {
		if (deletingId) return;
		deletingId = id;
		try {
			await api.deleteHistoryItem(id);
			onHistoryChange?.(history.filter((r) => r.id !== id));
		} catch {
			// Ignore delete failure if DB unavailable
		} finally {
			deletingId = null;
		}
	}

	async function handleConfirmClearAll() {
		if (clearingAll) return;
		clearingAll = true;
		try {
			await api.clearHistory();
			onHistoryChange?.([]);
			showClearModal = false;
		} finally {
			clearingAll = false;
		}
	}

	function statusLabel(status: string): string {
		if (status === 'done') return $t('history.statusDone');
		if (status === 'cancelled') return $t('history.statusCancelled');
		return $t('history.statusFailed');
	}

	function badgeStatus(status: string): MonochromeStatus {
		if (status === 'done') return 'done';
		if (status === 'cancelled') return 'queued';
		return 'failed';
	}
</script>

<div class="flex flex-col gap-2.5">
	<div class="flex items-center justify-between gap-2 pb-0.5">
		<h2 class="font-display text-xs font-semibold uppercase tracking-[0.06em] text-[var(--color-ink-muted)]">
			{$t('history.title')}
		</h2>
		{#if history.length > 0}
			<button
				type="button"
				onclick={() => (showClearModal = true)}
				class="cursor-pointer rounded-[var(--radius-sm)] px-2 py-0.5 text-[11px] font-medium text-[var(--color-ink-muted)] transition-all duration-150 hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)] active:scale-[0.97]"
			>
				{$t('history.clearAll')}
			</button>
		{/if}
	</div>

	{#if history.length === 0}
		<div class="rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-8 text-center text-xs text-[var(--color-ink-muted)]">
			{$t('history.empty')}
		</div>
	{:else}
		<div class="flex flex-col gap-2.5">
			{#each history as row (row.id)}
				<div
					out:slide={{ duration: 180, easing: cubicOut }}
					class="flex flex-col gap-1.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 py-3 transition-colors duration-150 hover:border-[var(--color-ink-muted)]"
				>
					<div class="flex items-center justify-between gap-2">
						<span class="truncate font-display text-[13.5px] font-semibold leading-[18px] tracking-[-0.01em] text-[var(--color-ink)]">
							{projectDisplayName(row.project_path)}
						</span>
						<StatusBadge status={badgeStatus(row.status)} label={statusLabel(row.status)} />
					</div>

					<div class="flex items-center justify-between gap-2">
						<span class="truncate text-[11.5px] leading-4 text-[var(--color-ink-muted)]">
							{row.card_label} → {row.destination_name}
						</span>
						<span class="shrink-0 whitespace-nowrap font-mono text-[10.5px] text-[var(--color-ink-muted)]">
							{formatDate(row.started_at)}
						</span>
					</div>

					<div class="mt-0.5 flex items-center justify-between gap-2 border-t border-[var(--color-border)] pt-2">
						<div class="flex flex-wrap items-center gap-x-2.5 gap-y-1 font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
							<span>
								+{row.copied + row.renamed} · ↻{row.skipped} · ✕{row.failed} · {formatBytes(row.bytes)}
							</span>
							<span
								class="inline-flex items-center gap-1 text-[var(--color-ink)]"
								title={$t('history.duration')}
							>
								<svg class="h-3 w-3 shrink-0 text-[var(--color-ink-muted)]" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
									<circle cx="8" cy="8" r="6" />
									<path d="M8 4.5v3.75l2.25 1.25" />
								</svg>
								{formatDuration(row.started_at, row.finished_at)}
							</span>
						</div>

						<div class="flex shrink-0 items-center gap-1.5">
							<button
								type="button"
								onclick={() => handleOpenFolder(row)}
								disabled={openingId === row.id}
								class="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--color-border)] bg-[var(--color-subtle)] px-2.5 py-1 text-[11px] font-medium text-[var(--color-ink)] transition-all duration-150 hover:border-[var(--color-ink)] hover:bg-[var(--color-surface)] active:scale-[0.97] disabled:opacity-50"
							>
								<svg class="h-3.5 w-3.5 shrink-0" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
									<path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.8a1.5 1.5 0 0 1 1.15.54l.6.72a1 1 0 0 0 .77.36H12.5A1.5 1.5 0 0 1 14 6.12v5.38A1.5 1.5 0 0 1 12.5 13h-9A1.5 1.5 0 0 1 2 11.5v-7Z" />
								</svg>
								{$t('history.openFolder')}
							</button>
							<button
								type="button"
								onclick={() => handleDeleteItem(row.id)}
								disabled={deletingId === row.id}
								title={$t('history.deleteItem')}
								aria-label={$t('history.deleteItem')}
								class="inline-flex h-[26px] w-[26px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-sm)] border border-[var(--color-border)] bg-[var(--color-surface)] text-[var(--color-ink-muted)] transition-all duration-150 hover:border-[var(--color-ink)] hover:text-[var(--color-ink)] active:scale-[0.95] disabled:opacity-40"
							>
								<svg class="h-3.5 w-3.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
									<path d="M3 4.5h10M6 4.5V3a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v1.5m-5.5 0 .6 8a1 1 0 0 0 1 .9h3.8a1 1 0 0 0 1-.9l.6-8" />
								</svg>
							</button>
						</div>
					</div>

					{#if openErrorId === row.id}
						<p
							transition:fade={{ duration: 150 }}
							class="rounded-[var(--radius-sm)] border border-dashed border-[var(--color-ink-muted)] bg-[var(--color-subtle)] px-2.5 py-1.5 text-[11px] text-[var(--color-ink-muted)]"
						>
							{$t('history.openFolderError')}
						</p>
					{/if}
				</div>
			{/each}
		</div>
	{/if}
</div>

{#if showClearModal}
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
				{$t('history.clearModalTitle')}
			</h3>
			<p class="text-xs leading-[18px] text-[var(--color-ink-muted)]">
				{$t('history.clearModalDesc')}
			</p>
			<div class="mt-1 flex justify-end gap-2">
				<button
					type="button"
					disabled={clearingAll}
					onclick={() => (showClearModal = false)}
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] px-4 text-[13px] font-medium text-[var(--color-ink-muted)] transition-all duration-150 hover:bg-[var(--color-subtle)] hover:text-[var(--color-ink)] active:scale-[0.97] disabled:opacity-40"
				>
					{$t('history.cancel')}
				</button>
				<button
					type="button"
					disabled={clearingAll}
					onclick={handleConfirmClearAll}
					class="inline-flex h-[34px] cursor-pointer items-center justify-center rounded-[var(--radius-md)] bg-[var(--color-ink)] px-4 text-[13px] font-medium text-[var(--color-on-accent)] transition-all duration-150 hover:opacity-90 active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40"
				>
					{$t('history.confirmClear')}
				</button>
			</div>
		</div>
	</div>
{/if}
