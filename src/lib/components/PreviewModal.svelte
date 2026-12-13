<script lang="ts">
	import { onMount } from 'svelte';
	import { cubicOut } from 'svelte/easing';
	import { fade, fly, scale } from 'svelte/transition';
	import { api, formatBytes } from '$lib/api';
	import { t } from '$lib/i18n';
	import type { Card, MediaItem } from '$lib/types';

	let { card, onClose }: { card: Card; onClose: () => void } = $props();

	const COLS = 3;
	const GAP = 8;
	const PAD_X = 16;
	const META_HEIGHT = 44;

	let items = $state<MediaItem[]>([]);
	let loading = $state(true);
	let errorMsg = $state<string | null>(null);
	let filter = $state<'all' | 'Photo' | 'Video'>('all');
	let thumbs = $state<Record<string, string | null>>({});
	let zoomedItem = $state<{ item: MediaItem; thumbUrl: string } | null>(null);

	let scrollEl = $state<HTMLDivElement | null>(null);
	let scrollTop = $state(0);
	let viewportHeight = $state(540);
	let containerWidth = $state(408);

	const filtered = $derived(
		filter === 'all' ? items : items.filter((item) => item.kind === filter)
	);

	const maxConcurrent = $derived(card.device.startsWith('gvfs:') ? 2 : 4);
	const tileWidth = $derived(
		Math.max(80, (containerWidth - PAD_X * 2 - GAP * (COLS - 1)) / COLS)
	);
	const rowHeight = $derived(Math.ceil(tileWidth + META_HEIGHT + GAP));
	const totalRows = $derived(Math.ceil(filtered.length / COLS));
	const totalHeight = $derived(Math.max(0, totalRows * rowHeight - GAP));
	const startRow = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - 2));
	const endRow = $derived(
		Math.min(totalRows, Math.ceil((scrollTop + viewportHeight) / rowHeight) + 3)
	);
	const visibleItems = $derived(filtered.slice(startRow * COLS, endRow * COLS));
	const offsetY = $derived(startRow * rowHeight);

	// Viewport-priority thumbnail queue (plain mutable state to avoid reactive loops)
	let pendingQueue: string[] = [];
	const inFlight = new Set<string>();
	let destroyed = false;

	function pumpQueue() {
		while (!destroyed && inFlight.size < maxConcurrent && pendingQueue.length > 0) {
			const path = pendingQueue.shift();
			if (!path) break;
			if (path in thumbs || inFlight.has(path)) continue;
			inFlight.add(path);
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
					inFlight.delete(path);
					pumpQueue();
				});
		}
	}

	$effect(() => {
		const currentVisible = visibleItems;
		const visibleSet = new Set(currentVisible.map((i) => i.path));
		pendingQueue = pendingQueue.filter((p) => visibleSet.has(p));

		for (const item of currentVisible) {
			if (!(item.path in thumbs) && !inFlight.has(item.path) && !pendingQueue.includes(item.path)) {
				pendingQueue.push(item.path);
			}
		}
		pumpQueue();
	});

	function setFilter(next: 'all' | 'Photo' | 'Video') {
		filter = next;
		scrollTop = 0;
		scrollEl?.scrollTo({ top: 0 });
	}

	function handleScroll(e: Event) {
		const el = e.currentTarget as HTMLDivElement;
		scrollTop = el.scrollTop;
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
		let ro: ResizeObserver | null = null;
		const measure = () => {
			if (!scrollEl) return;
			viewportHeight = scrollEl.clientHeight || 540;
			containerWidth = scrollEl.clientWidth || 408;
		};
		measure();
		if (scrollEl && typeof ResizeObserver !== 'undefined') {
			ro = new ResizeObserver(measure);
			ro.observe(scrollEl);
		}

		api.listMedia(card.id)
			.then((res) => {
				items = res;
			})
			.catch((err) => {
				errorMsg = String(err);
			})
			.finally(() => {
				loading = false;
				measure();
			});

		return () => {
			destroyed = true;
			ro?.disconnect();
		};
	});
</script>

<div
	in:fly={{ y: 24, duration: 230, easing: cubicOut }}
	out:fly={{ y: 18, duration: 170, easing: cubicOut }}
	class="fixed inset-0 z-40 flex flex-col bg-[var(--color-canvas)] text-[var(--color-ink)]"
>
	<header class="flex items-center justify-between gap-2 border-b border-[var(--color-border)] bg-[var(--color-surface)] px-4 py-3">
		<div class="min-w-0">
			<h2 class="truncate font-display text-[15px] font-bold tracking-[-0.02em] text-[var(--color-ink)]">
				{$t('preview.title')}: {card.label} ({filtered.length})
			</h2>
		</div>
		<button
			type="button"
			onclick={onClose}
			class="inline-flex h-[34px] shrink-0 cursor-pointer items-center justify-center rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] px-3.5 text-[13px] font-medium text-[var(--color-ink)] transition-all duration-150 hover:bg-[var(--color-subtle)] active:scale-[0.97]"
		>
			{$t('preview.close')}
		</button>
	</header>

	<div class="flex items-center gap-1.5 border-b border-[var(--color-border)] bg-[var(--color-surface)] px-4 py-2.5">
		{#each ['all', 'Photo', 'Video'] as kind}
			<button
				type="button"
				onclick={() => setFilter(kind as 'all' | 'Photo' | 'Video')}
				class="cursor-pointer rounded-[var(--radius-sm)] px-2.5 py-[5px] text-xs font-medium transition-all duration-150 active:scale-[0.97] {filter === kind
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

	<div bind:this={scrollEl} onscroll={handleScroll} class="flex-1 overflow-y-auto px-4 py-3.5">
		{#if loading}
			<p class="py-12 text-center text-xs text-[var(--color-ink-muted)]">{$t('preview.loading')}</p>
		{:else if errorMsg}
			<p class="mx-auto max-w-sm rounded-[var(--radius-md)] border border-dashed border-[var(--color-ink)] bg-[var(--color-subtle)] px-3 py-2 text-center text-xs text-[var(--color-ink)]">
				{errorMsg}
			</p>
		{:else if filtered.length === 0}
			<p class="py-12 text-center text-xs text-[var(--color-ink-muted)]">{$t('preview.empty')}</p>
		{:else}
			<div class="relative w-full" style="height: {totalHeight}px;">
				<div
					class="grid grid-cols-3 gap-2"
					style="transform: translateY({offsetY}px);"
				>
					{#each visibleItems as item (item.path)}
						{@const thumbUrl = thumbs[item.path]}
						<button
							type="button"
							onclick={() => handleItemClick(item)}
							class="group relative flex cursor-pointer flex-col overflow-hidden rounded-[var(--radius-md)] border border-[var(--color-border)] bg-[var(--color-surface)] text-left transition-all duration-150 [contain:content] hover:border-[var(--color-ink)] active:scale-[0.98]"
						>
							<div class="relative aspect-square w-full overflow-hidden bg-[var(--color-subtle)]">
								{#if thumbUrl}
									<img
										src={thumbUrl}
										alt={item.name}
										class="h-full w-full animate-[ng-fade-in_180ms_ease-out] object-cover transition-transform duration-200 ease-out group-hover:scale-[1.03]"
										decoding="async"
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
			</div>
		{/if}
	</div>
</div>

{#if zoomedItem}
	<div
		transition:fade={{ duration: 160 }}
		class="fixed inset-0 z-50 flex flex-col items-center justify-center bg-black/85 p-4"
		role="dialog"
		aria-modal="true"
	>
		<div
			transition:scale={{ start: 0.94, duration: 190, easing: cubicOut }}
			class="flex w-full max-w-md flex-col items-center"
		>
			<div class="mb-2 flex w-full items-center justify-between gap-2 text-white">
				<span class="truncate font-mono text-xs font-medium">{zoomedItem.item.name}</span>
				<button
					type="button"
					onclick={() => (zoomedItem = null)}
					class="cursor-pointer rounded-[var(--radius-sm)] border border-white/20 bg-white/15 px-2.5 py-1 text-xs font-medium transition-all duration-150 hover:bg-white/25 active:scale-[0.97]"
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
	</div>
{/if}
