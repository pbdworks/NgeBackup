<script lang="ts">
	export type MonochromeStatus = 'detected' | 'queued' | 'running' | 'done' | 'failed' | 'ejected';

	let {
		status = 'detected',
		label
	}: {
		status?: MonochromeStatus;
		label: string;
	} = $props();

	const toneClass = $derived.by(() => {
		switch (status) {
			case 'queued':
				return 'border border-[var(--color-border)] bg-[var(--color-surface)] text-[var(--color-ink-muted)]';
			case 'running':
				return 'border border-[var(--color-ink-muted)] bg-[var(--color-subtle)] text-[var(--color-ink)]';
			case 'done':
			case 'ejected':
				return 'border border-[var(--color-ink)] bg-[var(--color-ink)] text-[var(--color-on-accent)]';
			case 'failed':
				return 'border-[1.5px] border-dashed border-[var(--color-ink)] bg-[var(--color-surface)] font-semibold text-[var(--color-ink)]';
			default:
				return 'border border-[var(--color-border)] bg-[var(--color-subtle)] text-[var(--color-ink)]';
		}
	});
</script>

<span
	class="inline-flex shrink-0 items-center whitespace-nowrap rounded-[var(--radius-sm)] px-2 py-[3px] text-[11px] font-medium leading-[14px] {toneClass}"
>
	{label}
</span>
