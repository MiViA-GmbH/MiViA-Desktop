import './app/styles.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { followChanges } from './app/change-feed';
import { App } from './app/providers';
import { queryClient } from './app/query-client';
import { router } from './app/router';
import { DROP_HOVER } from './entities/one-off/queries';
import { PLUGINS } from './entities/plugin/queries';
import { QUIT_REQUESTED } from './entities/setup/queries';
import { requestReport } from './entities/support/queries';
import { UPDATE } from './entities/update/queries';
import { changeLanguage, startI18n } from './shared/i18n/i18n';
import { commands, events } from './shared/ipc';
import type { Route } from './shared/ipc/bindings';

function openUpdates(): void {
	router.navigate({ to: '/settings/$section', params: { section: 'updates' } });
}

function openRoute(route: Route): void {
	if (route.kind === 'updates') {
		openUpdates();
	} else if (route.kind === 'plugins') {
		router.navigate({ to: '/settings/$section', params: { section: 'plugins' } });
	} else if (route.kind === 'folder') {
		router.navigate({ to: '/folders/$folderId', params: { folderId: route.id } });
	} else if (route.kind === 'series') {
		router.navigate({ to: '/series/$seriesId', params: { seriesId: route.id } });
	} else if (route.kind === 'image') {
		router.navigate({ to: '/preview/$seriesId/$itemId', params: { seriesId: route.seriesId, itemId: route.itemId } });
	} else {
		router.navigate({ to: '/' });
	}
}

async function start(root: HTMLElement): Promise<void> {
	if (import.meta.env.MODE === 'mock') {
		await import('./app/mock/ipc');
	}
	await followChanges(queryClient);
	await events.languageChanged.listen(({ payload }) => {
		changeLanguage(payload).then(() => queryClient.invalidateQueries());
	});
	await events.quitRequested.listen(() => {
		queryClient.setQueryData(QUIT_REQUESTED, true);
	});
	await events.dropHover.listen(({ payload }) => {
		queryClient.setQueryData(DROP_HOVER, payload);
	});
	await events.navigate.listen(({ payload }) => {
		const { route } = payload;
		if (route.kind === 'problemReport') {
			requestReport(queryClient, { trigger: 'manual', signature: null });
		} else {
			openRoute(route);
		}
	});
	await events.updateChanged.listen(() => {
		queryClient.invalidateQueries({ queryKey: UPDATE });
	});
	await events.pluginsChanged.listen(() => {
		queryClient.invalidateQueries({ queryKey: PLUGINS });
	});
	await events.updateNotice.listen(({ payload }) => {
		import('./entities/support/toasts').then(({ notifyUpdateNotice }) =>
			notifyUpdateNotice(payload, () => {
				commands.markUpdateSeen(true);
				openUpdates();
			}),
		);
	});
	await startI18n(await commands.getLocale());
	createRoot(root).render(
		<StrictMode>
			<App />
		</StrictMode>,
	);
}

const root = document.getElementById('root');
if (root) {
	start(root);
}
