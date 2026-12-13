<script lang="ts">
	let {
		size = 'sm',
		tone = 'default'
	}: {
		size?: 'sm' | 'md' | 'lg';
		tone?: 'default' | 'outline';
	} = $props();

	const sizeClass = $derived(
		size === 'lg' ? 'h-14 w-14' : size === 'md' ? 'h-8 w-8' : 'h-[22px] w-[22px]'
	);
</script>

<span class="inline-flex shrink-0 items-center justify-center" aria-hidden="true">
	<svg class="block {sizeClass}" viewBox="0 0 128 128" fill="none" xmlns="http://www.w3.org/2000/svg">
		{#if tone === 'outline'}
			<path
				d="M32 14H78L106 42V104C106 109.523 101.523 114 96 114H32C26.4772 114 22 109.523 22 104V24C22 18.4772 26.4772 14 32 14Z"
				fill="transparent"
				stroke="var(--color-ink-muted)"
				stroke-width="5"
			/>
			<circle cx="40" cy="34" r="7" fill="var(--color-ink)" />
			<path
				d="M64 46V78M49 65L64 80L79 65"
				stroke="var(--color-ink-muted)"
				stroke-width="8"
				stroke-linecap="round"
				stroke-linejoin="round"
			/>
			<path
				d="M44 95H84"
				stroke="var(--color-ink-muted)"
				stroke-width="8"
				stroke-linecap="round"
			/>
		{:else}
			<path
				d="M32 14H78L106 42V104C106 109.523 101.523 114 96 114H32C26.4772 114 22 109.523 22 104V24C22 18.4772 26.4772 14 32 14Z"
				fill="var(--color-ink)"
			/>
			<circle cx="40" cy="34" r="7" fill="var(--color-surface)" />
			<path
				d="M64 46V78M49 65L64 80L79 65"
				stroke="var(--color-surface)"
				stroke-width="8"
				stroke-linecap="round"
				stroke-linejoin="round"
			/>
			<path
				d="M44 95H84"
				stroke="var(--color-surface)"
				stroke-width="8"
				stroke-linecap="round"
			/>
		{/if}
	</svg>
</span>
