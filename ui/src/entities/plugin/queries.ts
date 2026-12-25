import { queryOptions } from '@tanstack/react-query';

import { commands } from '../../shared/ipc';

export const PLUGINS = ['plugins'] as const;

export const pluginsQuery = queryOptions({ queryKey: PLUGINS, queryFn: () => commands.listPlugins() });
