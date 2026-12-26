import '../../shared/ui/forms.css';

import { Button, Group, NativeSelect, PasswordInput, Stack, Switch, Text, TextInput } from '@mantine/core';
import { useMutation } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';

import { commands } from '../../shared/ipc';
import type { FieldProblem, FieldView } from '../../shared/ipc/bindings';
import { Notice } from '../../shared/ui/notice';
import { PathText } from '../../shared/ui/path-text';
import type { Draft, DraftValue } from './form';

type FieldProps = {
	field: FieldView;
	value: DraftValue | undefined;
	error: string | null;
	onChange: (value: DraftValue) => void;
};

function FolderField({ field, value, error, onChange }: FieldProps) {
	const { t } = useTranslation();
	const pick = useMutation({
		mutationFn: () => commands.pickFolder('legacy'),
		onSuccess: (picked) => picked && onChange({ pickId: picked.pickId, display: picked.folder.display }),
	});
	const shown = typeof value === 'object' ? value.display : String(value ?? '');
	return (
		<Stack gap={4}>
			<Text fw={500} size="sm">
				{field.title}
			</Text>
			{field.hint && (
				<Text c="dimmed" size="xs">
					{field.hint}
				</Text>
			)}
			<Group gap="sm" wrap="nowrap">
				{shown && <PathText size="sm">{shown}</PathText>}
				<Button
					aria-label={`${field.title}: ${t('desktop.wizard.folder.choose')}`}
					loading={pick.isPending}
					onClick={() => pick.mutate()}
					size="xs"
					variant="default"
				>
					{t('desktop.wizard.folder.choose')}
				</Button>
			</Group>
			{error && (
				<Text c="red.7" role="alert" size="sm">
					{error}
				</Text>
			)}
		</Stack>
	);
}

function commonProps({ field, error }: FieldProps) {
	return { label: field.title, description: field.hint, error, required: field.required };
}

function SwitchField({ field, value, error, onChange }: FieldProps) {
	return (
		<Switch
			checked={value === true}
			description={field.hint}
			error={error}
			label={field.title}
			onChange={(event) => onChange(event.currentTarget.checked)}
		/>
	);
}

function ChoiceField(props: FieldProps) {
	const { field, value, onChange } = props;
	const choices = field.choices.map((choice) => ({ value: choice.value, label: choice.title }));
	return (
		<NativeSelect
			{...commonProps(props)}
			data={value && field.required ? choices : [{ value: '', label: '' }, ...choices]}
			onChange={(event) => onChange(event.currentTarget.value)}
			value={String(value ?? '')}
		/>
	);
}

function PasswordField(props: FieldProps) {
	const { t } = useTranslation();
	const { field, value, onChange } = props;
	return (
		<PasswordInput
			{...commonProps(props)}
			autoComplete="off"
			description={field.isSaved ? t('desktop.plugins.keepPassword') : field.hint}
			onChange={(event) => onChange(event.currentTarget.value)}
			value={String(value ?? '')}
		/>
	);
}

function TextField(props: FieldProps) {
	const { field, value, onChange } = props;
	return (
		<TextInput
			{...commonProps(props)}
			autoComplete="off"
			inputMode={field.kind === 'number' ? 'decimal' : 'text'}
			onChange={(event) => onChange(event.currentTarget.value)}
			spellCheck={false}
			value={String(value ?? '')}
		/>
	);
}

const FIELDS = {
	text: TextField,
	number: TextField,
	password: PasswordField,
	choice: ChoiceField,
	switch: SwitchField,
	folder: FolderField,
} as const;

type PluginFieldsProps = {
	fields: FieldView[];
	draft: Draft;
	problems: FieldProblem[];
	onChange: (draft: Draft) => void;
};

export function PluginFields({ fields, draft, problems, onChange }: PluginFieldsProps) {
	const names = new Set(fields.map((field) => field.name));
	const general = problems.filter((problem) => !names.has(problem.field));
	return (
		<Stack gap="md">
			{fields.map((field) => {
				const Field = FIELDS[field.kind];
				return (
					<Field
						error={problems.find((problem) => problem.field === field.name)?.text ?? null}
						field={field}
						key={field.name}
						onChange={(value) => onChange({ ...draft, [field.name]: value })}
						value={draft[field.name]}
					/>
				);
			})}
			{general.map((problem) => (
				<Notice key={problem.text} tone="error">
					{problem.text}
				</Notice>
			))}
		</Stack>
	);
}
