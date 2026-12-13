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

<div class="fixed inset-0 z-40 flex flex-col bg-slate-50 dark:bg-slate-950">
	<header class="flex items-center justify-between border-b border-slate-200 px-3 py-2.5 dark:border-slate-800">
		<div class="min-w-0">
			<h2 class="truncate text-sm font-semibold">{$t('preview.title')}: {card.label}</h2>
		</div>
		<button
			type="button"
			onclick={onClose}
			class="rounded-md bg-slate-200 px-2.5 py-1 text-xs font-medium text-slate-800 hover:bg-slate-300 dark:bg-slate-800 dark:text-slate-100 dark:hover:bg-slate-700"
		>
			{$t('preview.close')}
		</button>
	</header>

	<div class="flex gap-1.5 border-b border-slate-200 px-3 py-2 dark:border-slate-800">
		{#each ['all', 'Photo', 'Video'] as kind}
			<button
				type="button"
				onclick={() => (filter = kind as 'all' | 'Photo' | 'Video')}
				class="rounded-md px-2.5 py-1 text-xs font-medium transition-colors {filter === kind
					? 'bg-blue-600 text-white'
					: 'bg-slate-200/70 text-slate-700 hover:bg-slate-200 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700'}"
			>
				{kind === 'all'
					? $t('preview.all')
					: kind === 'Photo'
						? $t('preview.photos')
						: $t('preview.videos')}
			</button>
		{/each}
	</div>

	<div class="flex-1 overflow-y-auto p-3">
		{#if loading}
			<p class="py-12 text-center text-xs text-slate-500">{$t('preview.loading')}</p>
		{:else if errorMsg}
			<p class="py-8 text-center text-xs text-red-500">{errorMsg}</p>
		{:else if filtered.length === 0}
			<p class="py-12 text-center text-xs text-slate-500">{$t('preview.empty')}</p>
		{:else}
			<div class="grid grid-cols-3 gap-2">
				{#each filtered as item (item.path)}
					{@const thumbUrl = thumbs[item.path]}
					<button
						type="button"
						use:lazyObserve={item.path}
						onclick={() => handleItemClick(item)}
						class="group relative flex flex-col overflow-hidden rounded-lg border border-slate-200 bg-white text-left transition hover:border-blue-500 dark:border-slate-800 dark:bg-slate-900"
					>
						<div class="relative aspect-square w-full overflow-hidden bg-slate-200 dark:bg-slate-800">
							{#if thumbUrl}
								<img
									src={thumbUrl}
									alt={item.name}
									class="h-full w-full object-cover"
									loading="lazy"
								/>
							{:else}
								<div class="flex h-full w-full flex-col items-center justify-center p-2 text-slate-400">
									<span class="text-xs font-semibold uppercase">{item.kind}</span>
									{#if item.path in thumbs && thumbUrl === null}
										<span class="mt-0.5 text-[10px]">{$t('preview.noThumb')}</span>
									{/if}
								</div>
							{/if}
							{#if item.kind === 'Video'}
								<span class="absolute right-1 bottom-1 rounded bg-black/75 px-1.5 py-0.5 text-[10px] font-medium text-white">
									▶
								</span>
							{/if}
						</div>
						<div class="px-1.5 py-1">
							<p class="truncate text-[11px] font-medium">{item.name}</p>
							<p class="text-[10px] text-slate-500 dark:text-slate-400">{formatBytes(item.size)}</p>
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
		<div class="mb-2 flex w-full max-w-md items-center justify-between text-white">
			<span class="truncate text-xs font-medium">{zoomedItem.item.name}</span>
			<button
				type="button"
				onclick={() => (zoomedItem = null)}
				class="rounded bg-white/15 px-2.5 py-1 text-xs hover:bg-white/25"
			>
				{$t('preview.close')}
			</button>
		</div>
		<img
			src={zoomedItem.thumbUrl}
			alt={zoomedItem.item.name}
			class="max-h-[75vh] max-w-full rounded-lg object-contain shadow-lg"
		/>
	</div>
{/if}
