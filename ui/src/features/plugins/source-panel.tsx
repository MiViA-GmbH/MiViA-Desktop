import { Button, Stack, Text } from '@mantine/core';
import { useMutation, useQuery } from '@tanstack/react-query';
import { useNavigate } from '@tanstack/react-router';
import { useTranslation } from 'react-i18next';

import { PluginForm } from '../../entities/plugin/plugin-form';
import { pluginsQuery, sourceQuery } from '../../entities/plugin/queries';
import { type SourceProblem, StatusText, useStatusText } from '../../entities/plugin/source-status';
import { commands } from '../../shared/ipc';
import type { SourceView } from '../../shared/ipc/bindings';
import { Notice } from '../../shared/ui/notice';
import { Panel } from '../../shared/ui/panel';

function OpenPluginButton({ source }: { source: SourceView }) {
	const { t } = useTranslation();
	const plugins = useQuery(pluginsQuery).data?.plugins ?? [];
	const plugin = plugins.find(({ id }) => id === source.pluginId);
	const open = useMutation({ mutationFn: () => commands.openPlugin(source.pluginId) });
	if (!plugin?.hasWindow) {
		return null;
	}
	return (
		<Button loading={open.isPending} onClick={() => open.mutate()} size="xs" variant="default">
			{t('desktop.plugins.openNamed', { name: source.title })}
		</Button>
	);
}

export function SourcePanel({ source }: { source: SourceView }) {
	const { t } = useTranslation();
	const { pluginId, folderId } = source;
	const isStopped = Boolean(source.status?.code);
	const fields = useQuery({ ...sourceQuery(pluginId, folderId), enabled: !isStopped });
	return (
		<Panel extra={<OpenPluginButton source={source} />} title={t('desktop.folder.sourcePanel', { name: source.title })}>
			<Stack gap="md">
				<StatusText status={source.status} />
				{fields.data && (
					<PluginForm
						fields={fields.data}
						key={`${pluginId}/${folderId}`}
						save={(values) => commands.savePluginSource(pluginId, folderId, values)}
					/>
				)}
			</Stack>
		</Panel>
	);
}

function ProblemNotice({ source, folder }: SourceProblem) {
	const { t } = useTranslation();
	const navigate = useNavigate();
	const text = useStatusText(source.status);
	return (
		<Notice title={`${source.title}: ${folder.name}`} tone="error">
			<Text size="sm">{text}</Text>
			<Button
				mt="xs"
				onClick={() => navigate({ to: '/folders/$folderId/settings', params: { folderId: folder.id } })}
				size="xs"
				variant="default"
			>
				{t('desktop.plugins.settings')}
			</Button>
		</Notice>
	);
}

export function SourceProblems({ problems }: { problems: SourceProblem[] }) {
	return problems.map(({ source, folder }) => <ProblemNotice folder={folder} key={folder.id} source={source} />);
}
