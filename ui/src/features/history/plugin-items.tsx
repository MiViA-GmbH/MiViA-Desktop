import { Menu } from '@mantine/core';
import { useMutation, useQuery } from '@tanstack/react-query';

import { pluginsQuery } from '../../entities/plugin/queries';
import { commands } from '../../shared/ipc';

export function PluginItems({ series }: { series: string }) {
	const plugins = useQuery(pluginsQuery).data?.plugins ?? [];
	const run = useMutation({
		mutationFn: ({ plugin, command }: { plugin: string; command: string }) =>
			commands.runPluginCommand(plugin, command, series),
	});
	return plugins.flatMap((plugin) =>
		plugin.seriesCommands.map((command) => (
			<Menu.Item
				key={`${plugin.id}/${command.id}`}
				onClick={() => run.mutate({ plugin: plugin.id, command: command.id })}
			>
				{command.title}
			</Menu.Item>
		)),
	);
}
