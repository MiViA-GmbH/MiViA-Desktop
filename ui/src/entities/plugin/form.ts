import type { FieldInput, FieldView } from '../../shared/ipc/bindings';

type Picked = { pickId: string; display: string };
export type DraftValue = string | boolean | Picked;
export type Draft = Record<string, DraftValue>;

function initial(field: FieldView): DraftValue {
	if (field.kind === 'switch') {
		return field.value?.kind === 'flag' && field.value.value;
	}
	return field.kind === 'password' ? '' : String(field.value?.value ?? '');
}

export function draftOf(fields: FieldView[]): Draft {
	return Object.fromEntries(fields.map((field) => [field.name, initial(field)]));
}

function isNumber(value: DraftValue | undefined): boolean {
	return typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value.replace(',', '.')));
}

function isValid(field: FieldView, value: DraftValue | undefined): boolean {
	const isEmpty = value === undefined || value === '';
	if (isEmpty) {
		return !field.required || (field.kind === 'password' && field.isSaved);
	}
	return field.kind !== 'number' || isNumber(value);
}

export function isComplete(fields: FieldView[], draft: Draft): boolean {
	return fields.every((field) => isValid(field, draft[field.name]));
}

function input(field: FieldView, value: DraftValue | undefined): FieldInput[] {
	const { name, kind } = field;
	if (typeof value === 'boolean') {
		return [{ name, value: { kind: 'flag', value } }];
	}
	if (typeof value === 'object') {
		return [{ name, value: { kind: 'text', value: value.pickId } }];
	}
	const isKept = kind === 'folder' || (value === '' && kind === 'password');
	if (value === undefined || isKept) {
		return [];
	}
	if (kind === 'number' && value !== '') {
		return [{ name, value: { kind: 'number', value: Number(value.replace(',', '.')) } }];
	}
	return [{ name, value: { kind: 'text', value } }];
}

export function inputsOf(fields: FieldView[], draft: Draft): FieldInput[] {
	return fields.flatMap((field) => input(field, draft[field.name]));
}

export function afterSave(draft: Draft, sent: Draft): Draft {
	const settle = ([name, value]: [string, DraftValue]): [string, DraftValue] => {
		if (typeof value === 'object' && value === sent[name]) {
			return [name, value.display];
		}
		return [name, value];
	};
	return Object.fromEntries(Object.entries(draft).map(settle));
}
