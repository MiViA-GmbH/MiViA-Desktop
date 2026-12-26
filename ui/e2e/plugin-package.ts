import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect } from '@playwright/test';

import { REPO, TARGET } from './stub-app';

const EXAMPLES = join(REPO, 'crates', 'plugin', 'example');

export function pack(name: 'example' | 'microscope', folder: string, target: string): void {
	const source = join(folder, 'source');
	const manifest = name === 'example' ? join(EXAMPLES, 'plugin.json') : join(EXAMPLES, 'src', name, 'plugin.json');
	mkdirSync(source, { recursive: true });
	cpSync(manifest, join(source, 'plugin.json'));
	cpSync(join(EXAMPLES, 'ui'), join(source, 'ui'), { recursive: true });
	cpSync(join(TARGET, `mivia-plugin-${name}.exe`), join(source, `mivia-plugin-${name}.exe`));
	const packed = spawnSync(join(TARGET, 'examples', 'pack.exe'), [source, target]);
	expect(packed.status, packed.stderr?.toString()).toBe(0);
}

export function found(folder: string, name: string): string[] {
	try {
		return (readdirSync(folder, { recursive: true }) as string[]).filter((path) => path.endsWith(name));
	} catch {
		return [];
	}
}
