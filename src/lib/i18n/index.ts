import { writable, derived } from 'svelte/store';
import id from './id.json';
import en from './en.json';

export type LangSetting = 'auto' | 'id' | 'en';
export type ResolvedLang = 'id' | 'en';

const dicts: Record<ResolvedLang, Record<string, unknown>> = { id, en };

export const languageSetting = writable<LangSetting>('auto');

export const resolvedLang = derived(languageSetting, ($setting): ResolvedLang => {
	if ($setting === 'id' || $setting === 'en') return $setting;
	if (typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('id')) {
		return 'id';
	}
	return 'en';
});

function lookup(obj: Record<string, unknown>, path: string): string {
	const parts = path.split('.');
	let cur: unknown = obj;
	for (const p of parts) {
		if (cur && typeof cur === 'object' && p in (cur as Record<string, unknown>)) {
			cur = (cur as Record<string, unknown>)[p];
		} else {
			return path;
		}
	}
	return typeof cur === 'string' ? cur : path;
}

export const t = derived(resolvedLang, ($lang) => {
	const dict = dicts[$lang] ?? dicts.en;
	return (key: string, params?: Record<string, string | number>): string => {
		let text = lookup(dict, key);
		if (params) {
			for (const [k, v] of Object.entries(params)) {
				text = text.replaceAll(`{${k}}`, String(v));
			}
		}
		return text;
	};
});
