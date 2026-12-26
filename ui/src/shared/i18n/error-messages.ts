import type { ParseKeys } from 'i18next';

const MESSAGES = {
	reportChanged: 'desktop.errors.reportChanged',
	reportMissing: 'desktop.errors.reportMissing',
	stillAnalyzing: 'desktop.errors.stillAnalyzing',
	notReplaceable: 'desktop.errors.notReplaceable',
	changedAfterMove: 'desktop.errors.changedAfterMove',
	notMoved: 'desktop.errors.notMoved',
	renameLocked: 'desktop.errors.renameLocked',
	noImages: 'desktop.errors.noImages',
	tooMany: 'desktop.errors.tooMany',
	backupInvalid: 'desktop.errors.backupInvalid',
	pickExpired: 'desktop.errors.pickExpired',
	reportExpired: 'desktop.errors.reportExpired',
	reportingOff: 'desktop.errors.reportingOff',
	noDownloads: 'desktop.errors.noDownloads',
	pluginSignature: 'desktop.errors.pluginSignature',
	pluginNewerApp: 'desktop.errors.pluginNewerApp',
	pluginOlder: 'desktop.errors.pluginOlder',
	pluginInvalid: 'desktop.errors.pluginInvalid',
	pluginChanged: 'desktop.errors.pluginChanged',
	pluginStart: 'desktop.errors.pluginStart',
	pluginField: 'desktop.errors.pluginField',
	pluginTooOld: 'desktop.errors.pluginTooOld',
	pluginFailed: 'desktop.errors.pluginFailed',
} as const;

function isKnown(code: string | null | undefined): code is keyof typeof MESSAGES {
	return code !== null && code !== undefined && code in MESSAGES;
}

export function messageKey(code: string | null | undefined): ParseKeys {
	return isKnown(code) ? MESSAGES[code] : 'desktop.errors.actionFailed';
}
