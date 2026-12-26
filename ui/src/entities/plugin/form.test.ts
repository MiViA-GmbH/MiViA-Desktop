import { describe, expect, it } from 'vitest';

import type { FieldKindView, FieldView } from '../../shared/ipc/bindings';
import { afterSave, draftOf, inputsOf, isComplete } from './form';

function field(name: string, kind: FieldKindView, changes: Partial<FieldView> = {}): FieldView {
	return { name, kind, title: name, hint: null, required: false, choices: [], value: null, isSaved: false, ...changes };
}

describe('plugin form', () => {
	it('starts from the saved values and never shows a password', () => {
		const fields = [
			field('port', 'number', { value: { kind: 'number', value: 80 } }),
			field('live', 'switch', { value: { kind: 'flag', value: true } }),
			field('password', 'password', { isSaved: true }),
		];
		expect(draftOf(fields)).toEqual({ port: '80', live: true, password: '' });
	});

	it('needs required fields and real numbers', () => {
		const fields = [field('address', 'text', { required: true }), field('port', 'number')];
		expect(isComplete(fields, { address: '', port: '' })).toBe(false);
		expect(isComplete(fields, { address: 'a', port: 'x' })).toBe(false);
		expect(isComplete(fields, { address: 'a', port: '1,5' })).toBe(true);
	});

	it('keeps a saved password that is left empty', () => {
		const fields = [field('password', 'password', { required: true, isSaved: true })];
		expect(isComplete(fields, { password: '' })).toBe(true);
		expect(inputsOf(fields, { password: '' })).toEqual([]);
		expect(inputsOf(fields, { password: 'new' })).toEqual([
			{ name: 'password', value: { kind: 'text', value: 'new' } },
		]);
	});

	it('sends a folder only as a pick', () => {
		const fields = [field('target', 'folder', { value: { kind: 'text', value: 'D:\\Old' } })];
		expect(inputsOf(fields, draftOf(fields))).toEqual([]);
		const picked = { target: { pickId: 'p1', display: 'D:\\New' } };
		expect(inputsOf(fields, picked)).toEqual([{ name: 'target', value: { kind: 'text', value: 'p1' } }]);
	});

	it('keeps no folder pick after a save, but one made meanwhile', () => {
		const sent = { a: { pickId: 'p1', display: 'D:\\A' }, b: { pickId: 'p2', display: 'D:\\B' }, port: '80' };
		const later = { pickId: 'p3', display: 'D:\\C' };
		expect(afterSave({ ...sent, b: later }, sent)).toEqual({ a: 'D:\\A', b: later, port: '80' });
	});

	it('clears an optional number or choice', () => {
		const fields = [
			field('port', 'number', { value: { kind: 'number', value: 80 } }),
			field('mode', 'choice', { choices: [{ value: 'a', title: 'A' }] }),
		];
		expect(inputsOf(fields, { port: '', mode: '' })).toEqual([
			{ name: 'port', value: { kind: 'text', value: '' } },
			{ name: 'mode', value: { kind: 'text', value: '' } },
		]);
	});

	it('sends numbers with a decimal comma and an emptied text', () => {
		const fields = [field('scale', 'number'), field('note', 'text')];
		expect(inputsOf(fields, { scale: '0,5', note: '' })).toEqual([
			{ name: 'scale', value: { kind: 'number', value: 0.5 } },
			{ name: 'note', value: { kind: 'text', value: '' } },
		]);
	});
});
