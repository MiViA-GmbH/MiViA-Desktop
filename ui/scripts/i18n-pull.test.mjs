import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { modelLabels, pull, sorted } from './i18n-pull.mjs';

describe('committed language files', () => {
	const files = [
		'src/shared/i18n/locales/desktop/en.json',
		'src/shared/i18n/locales/desktop/de.json',
		'../crates/adapters/server/labels/core.en.json',
		'../crates/adapters/server/labels/core.de.json',
	];

	it.each(files)('%s is sorted like the pull writes it', (path) => {
		const text = readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
		expect(text).toBe(`${JSON.stringify(sorted(JSON.parse(text)), null, '\t')}\n`);
	});
});

describe('pull', () => {
	const repo = {
		desktop: { nav: { overview: 'Overview', old: 'Old' }, about: { title: 'About' }, wizard: { next: 'Next' } },
	};
	const remote = {
		desktop: {
			nav: { overview: 'Start', fresh: 'New in Tolgee', old: { nested: 'x' } },
			about: { title: 'About MiViA' },
			wizard: { next: 'Continue' },
		},
		dashboard: { title: 'not ours' },
	};

	it('updates the texts of keys that exist in the repo and on the server', () => {
		const { file } = pull(repo, remote);
		expect(file.desktop.nav.overview).toBe('Start');
		expect(file.desktop.about.title).toBe('About MiViA');
		expect(file.desktop.wizard.next).toBe('Continue');
	});

	it('never adds or removes a key and reports the differences', () => {
		const { file, onlyRemote, onlyRepo } = pull(repo, remote);
		expect(file.desktop.nav).toEqual({ old: 'Old', overview: 'Start' });
		expect(onlyRemote).toEqual(['desktop.nav.fresh', 'desktop.nav.old.nested']);
		expect(onlyRepo).toEqual(['desktop.nav.old']);
	});

	it('sorts the keys', () => {
		const { file } = pull(repo, remote);
		expect(Object.keys(file.desktop)).toEqual(['about', 'nav', 'wizard']);
		expect(Object.keys(file.desktop.nav)).toEqual(['old', 'overview']);
	});
});

describe('modelLabels', () => {
	it('keeps only the sorted model tree', () => {
		const labels = modelLabels({ model: { b: 'B', a: 'A', feedback: { MAG: 'Mag' } }, feedback: { MAG: 'Mag' } });
		expect(labels).toEqual({ model: { a: 'A', b: 'B', feedback: { MAG: 'Mag' } } });
		expect(Object.keys(labels.model)).toEqual(['a', 'b', 'feedback']);
	});

	it('refuses a file without models', () => {
		expect(() => modelLabels({ model: {} })).toThrow();
	});
});
