import { queryOptions } from '@tanstack/react-query';

import { commands } from '../../shared/ipc';

export const PLUGINS = ['plugins'] as const;

export const pluginsQuery = queryOptions({ queryKey: PLUGINS, queryFn: () => commands.listPlugins() });

export const pluginSettingsQuery = (id: string) =>
	queryOptions({
		queryKey: ['plugin-settings', id],
		queryFn: () => commands.getPluginSettings(id),
		staleTime: 0,
		gcTime: 0,
	});

export const sourceQuery = (id: string, folder: string) =>
	queryOptions({
		queryKey: ['plugin-source', id, folder],
		queryFn: () => commands.getPluginSource(id, folder),
		staleTime: 0,
		gcTime: 0,
	});
