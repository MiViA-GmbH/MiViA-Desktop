import { Text } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import type { FolderView, PluginStatus, SourceView } from '../../shared/ipc/bindings';
import { pluginsQuery } from './queries';

export function useSource(folderId: string): SourceView | undefined {
	return useQuery(pluginsQuery).data?.sources.find((source) => source.folderId === folderId);
}

export function StatusText({ status }: { status: PluginStatus | null }) {
	const { t } = useTranslation();
	if (!status) {
		return null;
	}
	const text = status.text ?? (status.problem ? t('desktop.plugins.problem') : null);
	return (
		text && (
			<Text c={status.problem ? 'red.8' : 'stone.7'} size="xs">
				{text}
			</Text>
		)
	);
}

export type SourceProblem = { source: SourceView; folder: FolderView };

export function useSourceProblems(folders: FolderView[]): SourceProblem[] {
	const sources = useQuery(pluginsQuery).data?.sources ?? [];
	return sources.flatMap((source) => {
		const folder = folders.find(({ id }) => id === source.folderId);
		if (!(folder && source.status?.problem) || folder.paused) {
			return [];
		}
		return [{ source, folder }];
	});
}
