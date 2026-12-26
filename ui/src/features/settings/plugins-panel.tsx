import { Button, Group, List, Modal, Stack, Text } from '@mantine/core';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';

import { PluginForm } from '../../entities/plugin/plugin-form';
import { PLUGINS, pluginSettingsQuery, pluginsQuery } from '../../entities/plugin/queries';
import { StatusText } from '../../entities/plugin/source-status';
import { messageKey } from '../../shared/i18n/error-messages';
import { commands } from '../../shared/ipc';
import type { PluginOffer, PluginsView, PluginView, RejectedPlugin } from '../../shared/ipc/bindings';

const CAPABILITIES = {
	'app.read': 'desktop.plugins.can.appRead',
	'account.read': 'desktop.plugins.can.accountRead',
	'folders.read': 'desktop.plugins.can.foldersRead',
	'models.read': 'desktop.plugins.can.modelsRead',
	'series.read': 'desktop.plugins.can.seriesRead',
	'results.read': 'desktop.plugins.can.resultsRead',
	'images.read': 'desktop.plugins.can.imagesRead',
	'reports.read': 'desktop.plugins.can.reportsRead',
	'images.save': 'desktop.plugins.can.imagesSave',
	'series.control': 'desktop.plugins.can.seriesControl',
	'reports.create': 'desktop.plugins.can.reportsCreate',
	'folders.control': 'desktop.plugins.can.foldersControl',
	'app.notify': 'desktop.plugins.can.appNotify',
	'app.open': 'desktop.plugins.can.appOpen',
	'ui.window': 'desktop.plugins.can.uiWindow',
	'ui.command': 'desktop.plugins.can.uiCommand',
	'settings.own': 'desktop.plugins.can.settingsOwn',
	'status.show': 'desktop.plugins.can.statusShow',
	'source.provide': 'desktop.plugins.can.sourceProvide',
} as const;

function isListed(name: string): name is keyof typeof CAPABILITIES {
	return name in CAPABILITIES;
}

function usePlugins() {
	const client = useQueryClient();
	return (view: PluginsView) => client.setQueryData(PLUGINS, view);
}

function Heading({ text }: { text: string }) {
	return (
		<Text c="jade.8" component="span" fw={700} size="lg">
			{text}
		</Text>
	);
}

function InstallDialog({ offer, onClose }: { offer: PluginOffer; onClose: () => void }) {
	const { t } = useTranslation();
	const update = usePlugins();
	const { plugin, installedVersion } = offer;
	const install = useMutation({
		mutationFn: () => commands.installPlugin(offer.pickId),
		onSuccess: update,
		onSettled: onClose,
	});
	return (
		<Modal
			centered
			closeButtonProps={{ 'aria-label': t('desktop.custom.cancel') }}
			onClose={onClose}
			opened
			title={<Heading text={t('desktop.plugins.installTitle', { name: plugin.name })} />}
		>
			<Stack gap="md">
				<Text size="sm">
					{installedVersion
						? t('desktop.plugins.replaces', { from: installedVersion, to: plugin.version })
						: t('desktop.plugins.version', { version: plugin.version })}
				</Text>
				<Stack gap="xs">
					<Text fw={500} size="sm">
						{t('desktop.plugins.canTitle')}
					</Text>
					<List size="sm">
						{plugin.capabilities.filter(isListed).map((name) => (
							<List.Item key={name}>{t(CAPABILITIES[name])}</List.Item>
						))}
					</List>
				</Stack>
				<Group gap="sm" justify="flex-end">
					<Button data-autofocus onClick={onClose} variant="default">
						{t('desktop.custom.cancel')}
					</Button>
					<Button loading={install.isPending} onClick={() => install.mutate()}>
						{t('desktop.plugins.install')}
					</Button>
				</Group>
			</Stack>
		</Modal>
	);
}

type Named = Pick<PluginView, 'id' | 'name'>;

function RemoveDialog({ plugin, onClose }: { plugin: Named; onClose: () => void }) {
	const { t } = useTranslation();
	const update = usePlugins();
	const remove = useMutation({
		mutationFn: () => commands.removePlugin(plugin.id),
		onSuccess: update,
		onSettled: onClose,
	});
	return (
		<Modal
			centered
			closeButtonProps={{ 'aria-label': t('desktop.custom.cancel') }}
			onClose={onClose}
			opened
			title={<Heading text={t('desktop.plugins.removeTitle', { name: plugin.name })} />}
		>
			<Stack gap="md">
				<Text size="sm">{t('desktop.plugins.removeText')}</Text>
				<Group gap="sm" justify="flex-end">
					<Button data-autofocus onClick={onClose} variant="default">
						{t('desktop.custom.cancel')}
					</Button>
					<Button loading={remove.isPending} onClick={() => remove.mutate()}>
						{t('desktop.plugins.remove')}
					</Button>
				</Group>
			</Stack>
		</Modal>
	);
}

function SettingsDialog({ plugin, onClose }: { plugin: PluginView; onClose: () => void }) {
	const { t } = useTranslation();
	const fields = useQuery(pluginSettingsQuery(plugin.id)).data;
	return (
		<Modal
			centered
			closeButtonProps={{ 'aria-label': t('desktop.custom.cancel') }}
			onClose={onClose}
			opened
			title={<Heading text={t('desktop.plugins.settingsNamed', { name: plugin.name })} />}
		>
			{fields && (
				<PluginForm
					fields={fields}
					onSaved={onClose}
					save={(values) => commands.savePluginSettings(plugin.id, values)}
				/>
			)}
		</Modal>
	);
}

function SettingsButton({ plugin }: { plugin: PluginView }) {
	const { t } = useTranslation();
	const [opened, setOpened] = useState(false);
	return (
		<>
			<Button
				aria-label={t('desktop.plugins.settingsNamed', { name: plugin.name })}
				onClick={() => setOpened(true)}
				size="xs"
				variant="default"
			>
				{t('desktop.plugins.settings')}
			</Button>
			{opened && <SettingsDialog onClose={() => setOpened(false)} plugin={plugin} />}
		</>
	);
}

function RemoveButton({ name, onClick }: { name: string; onClick: () => void }) {
	const { t } = useTranslation();
	return (
		<Button aria-label={t('desktop.plugins.removeNamed', { name })} onClick={onClick} size="xs" variant="subtle">
			{t('desktop.plugins.remove')}
		</Button>
	);
}

function RejectedRow({ plugin, onRemove }: { plugin: RejectedPlugin; onRemove: () => void }) {
	const { t } = useTranslation();
	return (
		<Group justify="space-between" wrap="nowrap">
			<Stack gap={0} miw={0}>
				<Text fw={500} size="sm" truncate>
					{plugin.id}
				</Text>
				<Text c="red.8" size="xs">
					{t(messageKey(plugin.code))}
				</Text>
			</Stack>
			<RemoveButton name={plugin.id} onClick={onRemove} />
		</Group>
	);
}

function PluginRow({ plugin, onRemove }: { plugin: PluginView; onRemove: () => void }) {
	const { t } = useTranslation();
	const open = useMutation({ mutationFn: () => commands.openPlugin(plugin.id) });
	return (
		<Group justify="space-between" wrap="nowrap">
			<Stack gap={0} miw={0}>
				<Text fw={500} size="sm" truncate>
					{plugin.name}
				</Text>
				<Text c="stone.7" size="xs">
					{t('desktop.plugins.version', { version: plugin.version })}
				</Text>
				<StatusText status={plugin.status} />
			</Stack>
			<Group gap="sm" wrap="nowrap">
				{plugin.hasSettings && <SettingsButton plugin={plugin} />}
				{plugin.hasWindow && (
					<Button
						aria-label={t('desktop.plugins.openNamed', { name: plugin.name })}
						loading={open.isPending}
						onClick={() => open.mutate()}
						size="xs"
						variant="default"
					>
						{t('desktop.plugins.open')}
					</Button>
				)}
				<RemoveButton name={plugin.name} onClick={onRemove} />
			</Group>
		</Group>
	);
}

export function PluginsPanel() {
	const { t } = useTranslation();
	const view = useQuery(pluginsQuery).data;
	const [offer, setOffer] = useState<PluginOffer | null>(null);
	const [removing, setRemoving] = useState<Named | null>(null);
	const pick = useMutation({ mutationFn: () => commands.pickPlugin(), onSuccess: setOffer });
	if (!view) {
		return null;
	}
	return (
		<Stack gap="md">
			{view.plugins.length + view.rejected.length === 0 && <Text size="sm">{t('desktop.plugins.none')}</Text>}
			{view.plugins.map((plugin) => (
				<PluginRow key={plugin.id} onRemove={() => setRemoving(plugin)} plugin={plugin} />
			))}
			{view.rejected.map((plugin) => (
				<RejectedRow key={plugin.id} onRemove={() => setRemoving({ id: plugin.id, name: plugin.id })} plugin={plugin} />
			))}
			<Group>
				<Button loading={pick.isPending} onClick={() => pick.mutate()} size="xs" variant="default">
					{t('desktop.plugins.fromFile')}
				</Button>
			</Group>
			{offer && <InstallDialog offer={offer} onClose={() => setOffer(null)} />}
			{removing && <RemoveDialog onClose={() => setRemoving(null)} plugin={removing} />}
		</Stack>
	);
}
