import type { FieldInput, FieldView, FormOutcome, PluginsView, PluginView } from '../../shared/ipc/bindings';

const PLUGIN: PluginView = {
	id: 'example',
	name: 'Example plugin',
	version: '1.0.0',
	capabilities: ['app.read', 'folders.read', 'images.save', 'series.read', 'results.read', 'ui.window', 'ui.command'],
	hasWindow: true,
	hasSettings: false,
	seriesCommands: [{ id: 'export', title: 'Export results' }],
	sources: [],
	status: null,
};

function field(name: string, title: string, changes: Partial<FieldView>): FieldView {
	return {
		name,
		title,
		kind: 'text',
		hint: null,
		required: true,
		choices: [],
		value: null,
		isSaved: false,
		...changes,
	};
}

const ADDRESS = field('address', 'Address', { hint: 'IP address or name in the network' });
const FIELDS = [
	ADDRESS,
	field('password', 'Password', { kind: 'password' }),
	field('secure', 'Encrypted connection', { kind: 'switch', required: false }),
	field('calibration', 'Calibration folder', {
		kind: 'folder',
		required: false,
		hint: 'Files of the last calibration',
	}),
	field('images', 'Images per series', { kind: 'number', required: false, value: { kind: 'number', value: 1 } }),
];
const SAVED = [
	{ ...ADDRESS, value: { kind: 'text' as const, value: '10.0.0.7' } },
	field('password', 'Password', { kind: 'password', isSaved: true }),
	field('secure', 'Encrypted connection', { kind: 'switch', required: false }),
];

const MICROSCOPE: PluginView = {
	...PLUGIN,
	id: 'microscope',
	name: 'Example microscope',
	capabilities: ['settings.own', 'status.show', 'source.provide'],
	hasSettings: true,
	seriesCommands: [],
	sources: [{ id: 'camera', title: 'Example microscope', fields: FIELDS }],
};

const NONE: PluginsView = { available: true, plugins: [], rejected: [], sources: [] };
const ONE: PluginsView = { ...NONE, plugins: [PLUGIN] };
const OLD: PluginsView = {
	...NONE,
	rejected: [{ id: 'camera', code: 'pluginTooOld' }],
	sources: [
		{
			folderId: '1',
			pluginId: 'camera',
			title: 'camera',
			status: { text: null, code: 'pluginTooOld', problem: true },
		},
	],
};
const SOURCE: PluginsView = {
	...NONE,
	plugins: [MICROSCOPE],
	sources: [
		{
			folderId: '1',
			pluginId: 'microscope',
			title: 'Example microscope',
			status: { text: 'Connected to 10.0.0.7', problem: false, code: null },
		},
		{
			folderId: '2',
			pluginId: 'microscope',
			title: 'Example microscope',
			status: { text: 'The microscope does not answer.', problem: true, code: null },
		},
	],
};
const START: Record<string, PluginsView> = {
	plugins: ONE,
	'plugins-empty': NONE,
	'plugins-old': OLD,
	'plugins-source': SOURCE,
};

const WRONG: FormOutcome = {
	problems: [
		{ field: 'address', text: 'The microscope does not answer.' },
		{ field: 'secure', text: 'The microscope needs an encrypted connection.' },
	],
	text: null,
	folderId: null,
};

function checked(values: FieldInput[]): FormOutcome {
	const isWrong = values.some(({ value }) => value.value === 'wrong');
	return isWrong ? WRONG : { problems: [], text: null, folderId: '1' };
}

export function pluginResponses(scenario: string): Record<string, (args?: unknown) => unknown> {
	let view = START[scenario] ?? { ...NONE, available: false };
	const change = (next: PluginsView) => () => {
		view = next;
		return view;
	};
	return {
		list_plugins: () => view,
		run_plugin_command: () => '12 images exported',
		pick_plugin: () => ({ pickId: 'p1', plugin: PLUGIN, installedVersion: null }),
		install_plugin: change(ONE),
		remove_plugin: change(NONE),
		get_plugin_settings: () => [field('license', 'License key', { kind: 'password', required: false })],
		save_plugin_settings: () => checked([]),
		get_plugin_source: () => SAVED,
		save_plugin_source: (args) => checked((args as { values: FieldInput[] }).values),
		add_plugin_source: (args) => checked((args as { source: { values: FieldInput[] } }).source.values),
	};
}
