import '../shared/ui/forms.css';

import { Button, Group, Loader, Stack, Text } from '@mantine/core';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { createLazyRoute, useNavigate } from '@tanstack/react-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ModelChoices } from '../entities/catalogue/model-choices';
import { type Draft, draftOf, inputsOf, isComplete } from '../entities/plugin/form';
import { PluginFields } from '../entities/plugin/plugin-fields';
import { PLUGINS, pluginsQuery } from '../entities/plugin/queries';
import { catalogueQuery, setupQuery } from '../entities/setup/queries';
import { type Source, SourceChoice, sourcesOf } from '../features/plugins/source-choice';
import { PresetChoice, ReportChoice } from '../features/setup/arrival-choice';
import { FolderChoice, FolderDetails } from '../features/setup/folder-choice';
import { blockText } from '../features/setup/folder-text';
import { commands } from '../shared/ipc';
import type { ArrivalPreset, FolderPick, FormOutcome, ModelChoiceView, ReportMode } from '../shared/ipc/bindings';
import { Notice } from '../shared/ui/notice';
import { PageHeader } from '../shared/ui/page-header';
import { Panel } from '../shared/ui/panel';

type Form = {
	folder: FolderPick | null;
	reports: FolderPick | null;
	preset: ArrivalPreset;
	mode: ReportMode;
	models: ModelChoiceView[];
	include: boolean;
	source: Source | null;
	draft: Draft;
};

const EMPTY: Form = {
	folder: null,
	reports: null,
	preset: 'byHand',
	mode: 'subfolder',
	models: [],
	include: false,
	source: null,
	draft: {},
};

function useAdd(form: Form) {
	const navigate = useNavigate();
	const client = useQueryClient();
	return useMutation({
		mutationFn: async (pick: string): Promise<FormOutcome> => {
			const folder = {
				folderPick: pick,
				preset: form.preset,
				reportMode: form.mode,
				reportPick: form.reports?.pickId ?? null,
				models: form.models,
				includeExisting: form.include,
			};
			if (!form.source) {
				return { problems: [], text: null, folderId: await commands.addFolder(folder) };
			}
			const { plugin, offer } = form.source;
			const values = inputsOf(offer.fields, form.draft);
			return commands.addPluginSource(folder, { plugin: plugin.id, provider: offer.id, values });
		},
		onSuccess: async ({ folderId }) => {
			if (folderId) {
				await client.invalidateQueries({ queryKey: PLUGINS });
				navigate({ to: '/folders/$folderId', params: { folderId } });
			}
		},
	});
}

function ReportsPanel({ form, update }: { form: Form; update: (changes: Partial<Form>) => void }) {
	const pick = useMutation({
		mutationFn: () => commands.pickFolder('reports'),
		onSuccess: (reports) => reports && update({ reports, mode: 'custom' }),
	});
	const base = form.folder?.report;
	if (!base || !form.folder) {
		return null;
	}
	const display = {
		subfolder: base.display,
		beside: form.folder.folder.display,
		custom: form.reports?.folder.display ?? base.display,
	};
	return (
		<ReportChoice
			legacy={false}
			onMode={(mode) => update({ mode })}
			onPickCustom={() => pick.mutate()}
			report={{ ...base, mode: form.mode, display: display[form.mode] }}
		/>
	);
}

type SourceStepProps = {
	form: Form;
	problems: FormOutcome['problems'];
	update: (changes: Partial<Form>) => void;
};

function SourceStep({ form, problems, update }: SourceStepProps) {
	const { t } = useTranslation();
	const sources = sourcesOf(useQuery(pluginsQuery).data?.plugins ?? []);
	if (sources.length === 0) {
		return null;
	}
	return (
		<Panel title={t('desktop.addFolder.page.source')}>
			<Stack gap="md">
				<SourceChoice
					chosen={form.source}
					onChange={(source) => update({ source, draft: source ? draftOf(source.offer.fields) : {} })}
					sources={sources}
				/>
				{form.source && (
					<PluginFields
						draft={form.draft}
						fields={form.source.offer.fields}
						onChange={(draft) => update({ draft })}
						problems={problems}
					/>
				)}
			</Stack>
		</Panel>
	);
}

function NewFolder() {
	const { t } = useTranslation();
	const setup = useQuery(setupQuery).data;
	const catalogue = useQuery(catalogueQuery).data;
	const [form, setForm] = useState<Form>(EMPTY);
	const update = (changes: Partial<Form>) => {
		setForm({ ...form, ...changes });
	};
	const pick = useMutation({
		mutationFn: () => commands.pickFolder('input'),
		onSuccess: (folder) => folder && update({ folder, reports: null, mode: 'subfolder' }),
	});
	const add = useAdd(form);
	const isReady = !form.source || isComplete(form.source.offer.fields, form.draft);
	const chosen = form.folder?.folder ?? null;
	const blocked = chosen?.block ? blockText(chosen.block, t) : null;
	return (
		<>
			<PageHeader title={t('desktop.addFolder.page.title')} />
			<SourceStep form={form} problems={add.data?.problems ?? []} update={update} />
			<Panel title={form.source ? t('desktop.addFolder.page.saveTo') : t('desktop.addFolder.page.folder')}>
				<Stack gap="md">
					{!form.source && (
						<Text c="stone.8" size="sm">
							{t('desktop.wizard.folder.lead')}
						</Text>
					)}
					<FolderChoice busy={pick.isPending} error={blocked} folder={chosen} onChoose={() => pick.mutate()} />
					<FolderDetails
						folder={chosen}
						include={form.include}
						onInclude={(include) => update({ include })}
						remaining={setup?.connection?.remainingUploads ?? null}
					/>
				</Stack>
			</Panel>
			<Panel title={t('desktop.addFolder.page.arrival')}>
				<Stack gap="md">
					<Text c="stone.8" size="sm">
						{t('desktop.wizard.series.title')}
					</Text>
					<PresetChoice onChange={(preset) => update({ preset })} preset={form.preset} />
					<ReportsPanel form={form} update={update} />
				</Stack>
			</Panel>
			<Panel title={t('desktop.addFolder.page.models')}>
				{catalogue ? (
					<ModelChoices
						catalogue={catalogue}
						chosen={form.models}
						contact={setup?.supportContact ?? ''}
						error={null}
						host={setup?.host ?? ''}
						onChange={(models) => update({ models })}
					/>
				) : (
					<Loader aria-label={t('desktop.wizard.models.loading')} size="sm" />
				)}
				{catalogue && !catalogue.loaded && <Notice tone="warn">{t('desktop.wizard.models.loadFailed')}</Notice>}
			</Panel>
			<Group justify="flex-end">
				<Button
					disabled={!(form.folder && isReady) || Boolean(blocked)}
					loading={add.isPending}
					onClick={() => form.folder && add.mutate(form.folder.pickId)}
				>
					{t('desktop.addFolder.page.add')}
				</Button>
			</Group>
		</>
	);
}

export const NewFolderRoute = createLazyRoute('/app/folders/new')({ component: NewFolder });
