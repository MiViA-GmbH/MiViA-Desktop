import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '@playwright/test';

import { found, pack } from './plugin-package';
import { launch, REPO, type Running, STUB_KEY, shutdown } from './stub-app';

const RUN = join(REPO, 'target', 'e2e-run', `microscope-${Date.now()}`);
const WATCHED = join(RUN, 'Schliffbilder');
const IMAGES = join(RUN, 'Keyence');
const PACKAGE = join(RUN, 'microscope.mivia-plugin');
const LOCAL = join(RUN, 'appdata');
const PASSWORD = 'correct-horse-battery';

test.describe
	.serial('a microscope as an image source', () => {
		let running: Running;

		test.beforeAll(async () => {
			mkdirSync(WATCHED, { recursive: true });
			mkdirSync(IMAGES, { recursive: true });
			pack('microscope', RUN, PACKAGE);
			running = await launch({
				LOCALAPPDATA: LOCAL,
				MIVIA_E2E_ACCESS_KEY: STUB_KEY,
				MIVIA_E2E_ACCOUNT_ID: 'stub-account',
				MIVIA_E2E_FOLDER: WATCHED,
				MIVIA_E2E_MODEL: '00000009-0000-4000-8000-000000000001',
				MIVIA_E2E_QUIET_SECS: '600',
				MIVIA_E2E_PICK_FOLDER: IMAGES,
				MIVIA_E2E_PLUGIN: PACKAGE,
			});
		});

		test.afterAll(async () => {
			await shutdown(running);
		});

		test('it is added next to the folders and its images become a series', async () => {
			test.setTimeout(120_000);
			const { page } = running;
			await page.getByRole('link', { name: 'Settings' }).click({ timeout: 30_000 });
			await page.getByRole('link', { name: 'Plugins' }).click();
			await page.getByRole('button', { name: 'Install from file' }).click();
			await expect(page.getByRole('dialog').getByText('Add images from a device')).toBeVisible();
			await page.getByRole('dialog').getByRole('button', { name: 'Install', exact: true }).click();
			await expect(page.getByText('Version 1.0.0')).toBeVisible();

			await page.getByRole('link', { name: 'Add input folder' }).click();
			await page.getByRole('radio', { name: /Example microscope/ }).click();
			await page.getByRole('textbox', { name: 'Address' }).fill('10.0.0.7');
			await page.getByRole('textbox', { name: 'Password' }).fill(PASSWORD);
			await page.getByRole('textbox', { name: 'Images per series' }).fill('3');
			await page.getByRole('button', { name: 'Choose folder…' }).click();
			await page.getByRole('checkbox').first().click();
			await page.getByRole('button', { name: 'Add folder' }).click();

			await expect(page.getByRole('heading', { name: 'Keyence' })).toBeVisible();
			await expect.poll(() => found(IMAGES, '.png').length, { timeout: 30_000 }).toBeGreaterThanOrEqual(3);
			await page.getByRole('link', { name: 'Overview' }).click();
			await expect(page.getByText('Connected to 10.0.0.7')).toBeVisible();
			await page.getByRole('link', { name: 'History', exact: true }).click();
			await expect(page.getByRole('row').filter({ hasText: 'Keyence' }).first()).toContainText('3', {
				timeout: 60_000,
			});
		});

		test('its password is not readable in the saved settings', () => {
			const [settings] = found(LOCAL, 'settings.json').filter((path) => path.includes('microscope'));
			const text = readFileSync(join(LOCAL, settings ?? ''), 'utf8');
			expect(text).toContain('10.0.0.7');
			expect(text).not.toContain(PASSWORD);
			const bytes = [...PASSWORD].map((letter) => letter.charCodeAt(0)).join(',');
			expect(text).not.toContain(bytes);
		});

		test('pausing the folder stops it and resuming starts it again', async () => {
			const { page } = running;
			const count = () => found(IMAGES, '.png').length;
			await page.getByRole('link', { name: 'Keyence' }).first().click();
			await page.getByRole('button', { name: 'Pause' }).click();
			await expect(page.getByRole('button', { name: 'Resume' })).toBeVisible();
			await page.waitForTimeout(1000);
			const before = count();
			await page.getByRole('button', { name: 'Resume' }).click();
			await expect.poll(count, { timeout: 30_000 }).toBe(before + 3);
			await page.getByRole('link', { name: 'History', exact: true }).click();
			const series = page.getByRole('row').filter({ hasText: 'Keyence' });
			await expect(series).toHaveCount(before / 3 + 1, { timeout: 30_000 });
		});

		test('a plugin that ended is shown and started again', async () => {
			test.setTimeout(90_000);
			const { page } = running;
			const before = found(IMAGES, '.png').length;
			spawnSync('taskkill', ['/F', '/IM', 'mivia-plugin-microscope.exe']);
			await page.getByRole('link', { name: 'Overview' }).click();
			await expect(page.getByRole('alert').filter({ hasText: 'The plugin has a problem.' })).toBeVisible({
				timeout: 15_000,
			});
			await expect.poll(() => found(IMAGES, '.png').length, { timeout: 40_000 }).toBe(before + 3);
			await expect(page.getByText('Connected to 10.0.0.7')).toBeVisible();
		});
	});
