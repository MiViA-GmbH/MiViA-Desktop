import type { PluginsView } from '../../shared/ipc/bindings';

const PLUGIN = {
	id: 'example',
	name: 'Example plugin',
	version: '1.0.0',
	capabilities: ['app.read', 'folders.read', 'images.save', 'series.read', 'results.read', 'ui.window', 'ui.command'],
	hasWindow: true,
	seriesCommands: [{ id: 'export', title: 'Export results' }],
};

const NONE: PluginsView = { available: true, plugins: [], rejected: [] };
const ONE: PluginsView = { available: true, plugins: [PLUGIN], rejected: [] };
const OLD: PluginsView = { ...NONE, rejected: [{ id: 'camera', code: 'pluginTooOld' }] };
const START: Record<string, PluginsView> = { plugins: ONE, 'plugins-empty': NONE, 'plugins-old': OLD };

export function pluginResponses(scenario: string): Record<string, () => unknown> {
	let view = START[scenario] ?? { ...NONE, available: false };
	const change = (next: PluginsView) => () => {
		view = next;
		return view;
	};
	return {
		list_plugins: () => view,
		pick_plugin: () => ({ pickId: 'p1', plugin: PLUGIN, installedVersion: null }),
		install_plugin: change(ONE),
		remove_plugin: change(NONE),
	};
}
