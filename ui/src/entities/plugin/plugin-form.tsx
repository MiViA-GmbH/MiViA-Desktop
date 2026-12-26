import { Button, Group, Stack, Text } from '@mantine/core';
import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { FieldInput, FieldView, FormOutcome } from '../../shared/ipc/bindings';
import { afterSave, type Draft, draftOf, inputsOf, isComplete } from './form';
import { PluginFields } from './plugin-fields';
import { PLUGINS } from './queries';

type PluginFormProps = {
	fields: FieldView[];
	save: (values: FieldInput[]) => Promise<FormOutcome>;
	onSaved?: () => void;
};

export function PluginForm({ fields, save, onSaved }: PluginFormProps) {
	const { t } = useTranslation();
	const client = useQueryClient();
	const [draft, setDraft] = useState(() => draftOf(fields));
	const saving = useMutation({
		mutationFn: (sent: Draft) => save(inputsOf(fields, sent)),
		onSuccess: async ({ problems }, sent) => {
			if (problems.length === 0) {
				setDraft((current) => afterSave(current, sent));
			}
			await client.invalidateQueries({ queryKey: PLUGINS });
			if (problems.length === 0) {
				onSaved?.();
			}
		},
	});
	const problems = saving.data?.problems ?? [];
	const isSaved = saving.data !== undefined && problems.length === 0;
	return (
		<Stack gap="md">
			<PluginFields
				draft={draft}
				fields={fields}
				onChange={(next) => {
					saving.reset();
					setDraft(next);
				}}
				problems={problems}
			/>
			<Group gap="sm" justify="flex-end">
				{isSaved && (
					<Text c="stone.7" role="status" size="sm">
						{saving.data?.text ?? t('desktop.plugins.saved')}
					</Text>
				)}
				<Button disabled={!isComplete(fields, draft)} loading={saving.isPending} onClick={() => saving.mutate(draft)}>
					{t('desktop.plugins.save')}
				</Button>
			</Group>
		</Stack>
	);
}
