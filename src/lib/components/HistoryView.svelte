<script lang="ts">
	import { formatBytes } from '$lib/api';
	import { t } from '$lib/i18n';
	import type { BackupHistoryRow } from '$lib/types';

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
</script>

<div class="space-y-2.5">
	<h2 class="text-xs font-semibold uppercase tracking-wide text-slate-500 dark:text-slate-400">
		{$t('history.title')}
	</h2>

	{#if history.length === 0}
		<div class="rounded-xl border border-slate-200 bg-white p-8 text-center text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400">
			{$t('history.empty')}
		</div>
	{:else}
		<div class="space-y-2">
			{#each history as row (row.id)}
				<div class="rounded-xl border border-slate-200 bg-white p-3 text-xs dark:border-slate-800 dark:bg-slate-900">
					<div class="flex items-center justify-between gap-2">
						<span class="font-semibold">{row.card_label}</span>
						<span
							class="rounded px-1.5 py-0.5 text-[10px] font-medium {row.status === 'done'
								? 'bg-emerald-100 text-emerald-700 dark:bg-emerald-900/50 dark:text-emerald-300'
								: row.status === 'cancelled'
									? 'bg-amber-100 text-amber-700 dark:bg-amber-900/50 dark:text-amber-300'
									: 'bg-red-100 text-red-700 dark:bg-red-900/50 dark:text-red-300'}"
						>
							{statusLabel(row.status)}
						</span>
					</div>
					<p class="mt-1 truncate text-[11px] text-slate-600 dark:text-slate-300">
						{row.destination_name} → {row.project_path}
					</p>
					<div class="mt-1.5 flex items-center justify-between text-[11px] text-slate-500 dark:text-slate-400">
						<span>
							+{row.copied + row.renamed} • ↻{row.skipped} • ✕{row.failed} ({formatBytes(row.bytes)})
						</span>
						<span>{formatDate(row.started_at)}</span>
					</div>
				</div>
			{/each}
		</div>
	{/if}
</div>
