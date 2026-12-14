import { invoke, convertFileSrc } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
	AppVersionInfo,
	BackupErrorEvent,
	BackupHistoryRow,
	BackupProgress,
	BackupReport,
	Card,
	DuplicatePolicy,
	DuplicatePrecheck,
	MediaItem,
	ProjectEntry,
	Settings,
	UpdateInfo,
	UpdateProgress
} from './types';

export type ProjectChoice =
	| { existing: string }
	| { new: { date: string; name: string } };

export const api = {
	getSettings: () => invoke<Settings>('get_settings'),
	saveSettings: (settings: Settings) => invoke<Settings>('save_settings', { settings }),
	addDestination: (name: string, path: string) =>
		invoke<Settings>('add_destination', { name, path }),
	removeDestination: (id: string) => invoke<Settings>('remove_destination', { id }),
	listCards: () => invoke<Card[]>('list_cards'),
	listProjects: (destinationId: string) =>
		invoke<ProjectEntry[]>('list_projects', { destinationId }),
	precheckBackup: (request: {
		card_id: string;
		destination_id: string;
		project: ProjectChoice;
	}) => invoke<DuplicatePrecheck>('precheck_backup', { request }),
	startBackup: (request: {
		card_id: string;
		destination_id: string;
		project: ProjectChoice;
		eject_after: boolean;
		duplicate_policy?: DuplicatePolicy;
	}) => invoke<string>('start_backup', { request }),
	cancelBackup: () => invoke<boolean>('cancel_backup'),
	listMedia: (cardId: string) => invoke<MediaItem[]>('list_media', { cardId }),
	getThumbnail: (path: string) => invoke<string | null>('get_thumbnail', { path }),
	openExternal: (path: string) => invoke<void>('open_external', { path }),
	deleteVerified: (backupId: string, confirm: string) =>
		invoke<number>('delete_verified', { backupId, confirm }),
	ejectCard: (cardId: string) => invoke<void>('eject_card', { cardId }),
	getHistory: (limit = 50) => invoke<BackupHistoryRow[]>('get_history', { limit }),
	deleteHistoryItem: (id: string) => invoke<boolean>('delete_history_item', { id }),
	clearHistory: () => invoke<number>('clear_history'),
	getAppVersion: () => invoke<AppVersionInfo>('get_app_version'),
	checkForUpdates: () => invoke<UpdateInfo>('check_for_updates'),
	downloadAndInstallUpdate: (info: UpdateInfo) =>
		invoke<string>('download_and_install_update', { info }),

	pickDirectory: async (): Promise<string | null> => {
		const selected = await open({ directory: true, multiple: false });
		return typeof selected === 'string' ? selected : null;
	},

	toAssetUrl: (path: string) => convertFileSrc(path),

	onCardsChanged: (cb: (cards: Card[]) => void): Promise<UnlistenFn> =>
		listen<Card[]>('cards-changed', (e) => cb(e.payload)),
	onBackupProgress: (cb: (progress: BackupProgress) => void): Promise<UnlistenFn> =>
		listen<BackupProgress>('backup-progress', (e) => cb(e.payload)),
	onBackupFinished: (cb: (report: BackupReport) => void): Promise<UnlistenFn> =>
		listen<BackupReport>('backup-finished', (e) => cb(e.payload)),
	onBackupError: (cb: (err: BackupErrorEvent) => void): Promise<UnlistenFn> =>
		listen<BackupErrorEvent>('backup-error', (e) => cb(e.payload)),
	onUpdateProgress: (cb: (progress: UpdateProgress) => void): Promise<UnlistenFn> =>
		listen<UpdateProgress>('update-progress', (e) => cb(e.payload))
};

export function formatBytes(bytes: number): string {
	const units = ['B', 'KB', 'MB', 'GB', 'TB'];
	let val = bytes;
	let i = 0;
	while (val >= 1024 && i < units.length - 1) {
		val /= 1024;
		i++;
	}
	return i === 0 ? `${bytes} B` : `${val.toFixed(1)} ${units[i]}`;
}

export function formatEta(secs: number | null): string {
	if (secs == null || secs <= 0) return '—';
	const m = Math.floor(secs / 60);
	const s = secs % 60;
	return m > 0 ? `${m}m ${s}s` : `${s}s`;
}
