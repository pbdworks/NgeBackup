<script lang="ts">
	import { formatBytes } from '$lib/api';
	import { t } from '$lib/i18n';
	import type { BackupHistoryRow } from '$lib/types';
	import StatusBadge, { type MonochromeStatus } from './StatusBadge.svelte';

	let { history }: { history: BackupHistoryRow[] } = $props();

	function formatDate(iso: string): string {
		const d = new Date(iso);
		return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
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
	<h2 class="pb-0.5 font-display text-xs font-semibold uppercase tracking-[0.06em] text-[var(--color-ink-muted)]">
		{$t('history.title')}
	</h2>

	{#if history.length === 0}
		<div class="rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] p-8 text-center text-xs text-[var(--color-ink-muted)]">
			{$t('history.empty')}
		</div>
	{:else}
		<div class="flex flex-col gap-2.5">
			{#each history as row (row.id)}
				<div class="flex flex-col gap-1.5 rounded-[var(--radius-lg)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 py-3">
					<div class="flex items-center justify-between gap-2">
						<span class="truncate text-[13px] font-semibold leading-[18px] text-[var(--color-ink)]">
							{row.card_label}
						</span>
						<StatusBadge status={badgeStatus(row.status)} label={statusLabel(row.status)} />
					</div>
					<p class="truncate font-mono text-[11px] leading-4 text-[var(--color-ink-muted)]">
						{row.destination_name} → {row.project_path}
					</p>
					<div class="flex items-center justify-between gap-2 text-[11px] leading-4 text-[var(--color-ink-muted)]">
						<span class="font-mono">
							+{row.copied + row.renamed} · ↻{row.skipped} · ✕{row.failed} ({formatBytes(row.bytes)})
						</span>
						<span class="shrink-0 whitespace-nowrap">{formatDate(row.started_at)}</span>
					</div>
				</div>
			{/each}
		</div>
	{/if}
</div>
