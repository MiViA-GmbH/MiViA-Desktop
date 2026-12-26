import { Menu } from '@mantine/core';
import { useMutation, useQuery } from '@tanstack/react-query';

import { pluginsQuery } from '../../entities/plugin/queries';
import { notifyAnswer } from '../../entities/support/toasts';
import { commands } from '../../shared/ipc';
import type { PluginView } from '../../shared/ipc/bindings';

type PluginCommand = PluginView['seriesCommands'][number];

export function PluginItems({ series }: { series: string }) {
	const plugins = useQuery(pluginsQuery).data?.plugins ?? [];
	const run = useMutation({
		mutationFn: ({ plugin, command }: { plugin: string; command: PluginCommand }) =>
			commands.runPluginCommand(plugin, command.id, series),
		onSuccess: (text, { command }) => text && notifyAnswer(command.title, text),
	});
	return plugins.flatMap((plugin) =>
		plugin.seriesCommands.map((command) => (
			<Menu.Item key={`${plugin.id}/${command.id}`} onClick={() => run.mutate({ plugin: plugin.id, command })}>
				{command.title}
			</Menu.Item>
		)),
	);
}
