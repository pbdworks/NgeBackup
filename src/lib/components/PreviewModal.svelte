<script lang="ts">
	import { onMount } from 'svelte';
	import { api, formatBytes } from '$lib/api';
	import { t } from '$lib/i18n';
	import type { Card, MediaItem } from '$lib/types';

	let { card, onClose }: { card: Card; onClose: () => void } = $props();

	let items = $state<MediaItem[]>([]);
	let loading = $state(true);
	let errorMsg = $state<string | null>(null);
	let filter = $state<'all' | 'Photo' | 'Video'>('all');
	let thumbs = $state<Record<string, string | null>>({});
	let zoomedItem = $state<{ item: MediaItem; thumbUrl: string } | null>(null);

	const filtered = $derived(
		filter === 'all' ? items : items.filter((item) => item.kind === filter)
	);

	// Concurrency-limited thumbnail queue (max 4 concurrent IPC calls)
	const pendingQueue: string[] = [];
	const requested = new Set<string>();
	let activeCount = 0;
	let destroyed = false;

	function pumpQueue() {
		while (!destroyed && activeCount < 4 && pendingQueue.length > 0) {
			const path = pendingQueue.shift();
			if (!path) break;
			activeCount++;
			api.getThumbnail(path)
				.then((res) => {
					if (!destroyed) {
						thumbs[path] = res ? api.toAssetUrl(res) : null;
					}
				})
				.catch(() => {
					if (!destroyed) {
						thumbs[path] = null;
					}
				})
				.finally(() => {
					activeCount--;
					pumpQueue();
				});
		}
	}

	function requestThumb(path: string) {
		if (requested.has(path)) return;
		requested.add(path);
		pendingQueue.push(path);
		pumpQueue();
	}

	function lazyObserve(node: HTMLElement, path: string) {
		const observer = new IntersectionObserver(
			(entries) => {
				for (const entry of entries) {
					if (entry.isIntersecting) {
						requestThumb(path);
						observer.unobserve(node);
					}
				}
			},
			{ rootMargin: '120px' }
		);
		observer.observe(node);
		return {
			destroy() {
				observer.disconnect();
			}
		};
	}

	async function handleItemClick(item: MediaItem) {
		if (item.kind === 'Video') {
			await api.openExternal(item.path);
		} else {
			const url = thumbs[item.path];
			if (url) {
				zoomedItem = { item, thumbUrl: url };
			} else {
				await api.openExternal(item.path);
			}
		}
	}

	onMount(() => {
		api.listMedia(card.id)
			.then((res) => {
				items = res;
			})
			.catch((err) => {
				errorMsg = String(err);
			})
			.finally(() => {
				loading = false;
			});
		return () => {
			destroyed = true;
		};
	});
</script>

<div class="fixed inset-0 z-40 flex flex-col bg-[var(--color-canvas)] text-[var(--color-ink)]">
	<header class="flex items-center justify-between border-b border-[var(--color-border)] bg-[var(--color-surface)] px-4 py-3">
		<div class="min-w-0">
			<h2 class="truncate font-display text-[15px] font-bold tracking-[-0.02em] text-[var(--color-ink)]">
				{$t('preview.title')}: {card.label}
			</h2>
		</div>
		<button
			type="button"
			onclick={onClose}
			class="inline-flex h-[34px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 text-[13px] font-medium text-[var(--color-ink)] transition-colors hover:bg-[var(--color-subtle)]"
		>
			{$t('preview.close')}
		</button>
	</header>

	<div class="flex items-center gap-1.5 border-b border-[var(--color-border)] bg-[var(--color-surface)] px-4 py-2.5">
		{#each ['all', 'Photo', 'Video'] as kind}
			<button
				type="button"
				onclick={() => (filter = kind as 'all' | 'Photo' | 'Video')}
				class="cursor-pointer rounded-[var(--radius-sm)] px-2.5 py-[5px] text-xs font-medium transition-colors {filter === kind
					? 'bg-[var(--color-ink)] text-[var(--color-on-accent)]'
					: 'bg-[var(--color-subtle)] text-[var(--color-ink-muted)] hover:text-[var(--color-ink)]'}"
			>
				{kind === 'all'
					? $t('preview.all')
					: kind === 'Photo'
						? $t('preview.photos')
						: $t('preview.videos')}
			</button>
		{/each}
	</div>

	<div class="flex-1 overflow-y-auto px-4 py-3.5">
		{#if loading}
			<p class="py-12 text-center text-xs text-[var(--color-ink-muted)]">{$t('preview.loading')}</p>
		{:else if errorMsg}
			<p class="mx-auto max-w-sm rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2 text-center text-xs text-[var(--color-ink)]">
				{errorMsg}
			</p>
		{:else if filtered.length === 0}
			<p class="py-12 text-center text-xs text-[var(--color-ink-muted)]">{$t('preview.empty')}</p>
		{:else}
			<div class="grid grid-cols-3 gap-2">
				{#each filtered as item (item.path)}
					{@const thumbUrl = thumbs[item.path]}
					<button
						type="button"
						use:lazyObserve={item.path}
						onclick={() => handleItemClick(item)}
						class="group relative flex cursor-pointer flex-col overflow-hidden rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] text-left transition-colors hover:border-[var(--color-ink)]"
					>
						<div class="relative aspect-square w-full overflow-hidden bg-[var(--color-subtle)]">
							{#if thumbUrl}
								<img
									src={thumbUrl}
									alt={item.name}
									class="h-full w-full object-cover"
									loading="lazy"
								/>
							{:else}
								<div class="flex h-full w-full flex-col items-center justify-center p-2 text-[var(--color-ink-muted)]">
									<span class="font-mono text-[10px] font-semibold uppercase tracking-wider">{item.kind}</span>
									{#if item.path in thumbs && thumbUrl === null}
										<span class="mt-0.5 text-[10px] font-medium">{$t('preview.noThumb')}</span>
									{/if}
								</div>
							{/if}
							{#if item.kind === 'Video'}
								<span class="absolute right-1.5 bottom-1.5 inline-flex h-[22px] w-[22px] items-center justify-center rounded-[6px] border border-white/15 bg-black/85 text-[9px] text-white">
									▶
								</span>
							{/if}
						</div>
						<div class="flex flex-col gap-0.5 px-2 py-1.5">
							<p class="truncate font-mono text-[10px] leading-[14px] text-[var(--color-ink)]">
								{item.name}
							</p>
							<p class="font-mono text-[10px] leading-[14px] text-[var(--color-ink-muted)]">
								{formatBytes(item.size)}
							</p>
						</div>
					</button>
				{/each}
			</div>
		{/if}
	</div>
</div>

{#if zoomedItem}
	<div
		class="fixed inset-0 z-50 flex flex-col items-center justify-center bg-black/85 p-4"
		role="dialog"
		aria-modal="true"
	>
		<div class="mb-2 flex w-full max-w-md items-center justify-between gap-2 text-white">
			<span class="truncate font-mono text-xs font-medium">{zoomedItem.item.name}</span>
			<button
				type="button"
				onclick={() => (zoomedItem = null)}
				class="cursor-pointer rounded-[var(--radius-sm)] border border-white/20 bg-white/15 px-2.5 py-1 text-xs font-medium hover:bg-white/25"
			>
				{$t('preview.close')}
			</button>
		</div>
		<img
			src={zoomedItem.thumbUrl}
			alt={zoomedItem.item.name}
			class="max-h-[75vh] max-w-full rounded-[var(--radius-md)] object-contain shadow-lg"
		/>
	</div>
{/if}
