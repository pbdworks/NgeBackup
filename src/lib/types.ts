export type CardKind =
	| 'Dcim'
	| 'SonyM4Root'
	| 'PrivateAvchd'
	| 'Avchd'
	| 'Panasonic'
	| 'CanonXf'
	| 'MpRoot'
	| 'XdRoot';

export type CardStatus = 'Detected' | 'Queued' | 'Running' | 'Done' | 'Failed' | 'Ejected';

export interface Card {
	id: string;
	label: string;
	device: string;
	mount_point: string;
	fs_uuid: string | null;
	kind: CardKind;
	total_bytes: number;
	photo_count: number;
	video_count: number;
	media_bytes: number;
	status: CardStatus;
	scanning?: boolean;
}

export interface Destination {
	id: string;
	name: string;
	path: string;
	online: boolean;
}

export interface Settings {
	destinations: Destination[];
	last_destination_id: string | null;
	language: 'auto' | 'id' | 'en';
	autostart: boolean;
	eject_after: boolean;
}

export interface ProjectEntry {
	folder_name: string;
	display_name: string;
	date: string;
	path: string;
}

export type ProgressPhase = 'Scanning' | 'Copying' | 'Verifying' | 'Done';

export interface BackupProgress {
	job_id: string;
	card_id: string;
	phase: ProgressPhase;
	files_done: number;
	files_total: number;
	bytes_done: number;
	bytes_total: number;
	speed_bps: number;
	eta_secs: number | null;
	current_file: string;
}

export type FileOutcome =
	| 'Copied'
	| 'Renamed'
	| 'Moved'
	| 'SkippedDuplicate'
	| { Failed: string };

export type DuplicatePolicy = 'Skip' | 'CopyAgain' | 'MoveExisting';

export interface DuplicatePrecheck {
	duplicate_count: number;
	total_files: number;
	existing_projects: string[];
}

export interface FileReport {
	src: string;
	dest: string | null;
	hash: string | null;
	size: number;
	outcome: FileOutcome;
}

export interface BackupReport {
	job_id: string;
	card_id: string;
	project_path: string;
	started_at: string;
	finished_at: string;
	copied: number;
	skipped: number;
	renamed: number;
	moved?: number;
	failed: number;
	bytes_copied: number;
	cancelled: boolean;
	all_verified: boolean;
	eject_after: boolean;
	files: FileReport[];
}

export interface BackupErrorEvent {
	job_id: string;
	card_id: string;
	error: string;
}

export type MediaKind = 'Photo' | 'Video';

export interface MediaItem {
	path: string;
	name: string;
	kind: MediaKind;
	size: number;
	mtime_secs: number;
	duration_secs: number | null;
	width: number | null;
	height: number | null;
}

export interface BackupHistoryRow {
	id: string;
	card_label: string;
	card_uuid: string | null;
	project_path: string;
	destination_name: string;
	started_at: string;
	finished_at: string;
	status: string;
	copied: number;
	skipped: number;
	renamed: number;
	moved?: number;
	failed: number;
	bytes: number;
}

export interface AppVersionInfo {
	version: string;
	install_kind: string;
	repo_url: string;
}

export interface UpdateInfo {
	current_version: string;
	latest_version: string;
	update_available: boolean;
	is_prerelease: boolean;
	install_kind: string;
	release_name: string;
	release_notes: string;
	release_url: string;
	published_at: string | null;
	asset_name: string | null;
	asset_size: number | null;
	download_url: string | null;
	checksum_url: string | null;
}

export interface UpdateProgress {
	phase: 'Downloading' | 'Verifying' | 'Installing' | 'Done' | string;
	downloaded: number;
	total: number | null;
}
