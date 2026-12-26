import { spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { type Browser, chromium, expect, type Page, test } from '@playwright/test';

import { launch, REPO, type Running, STUB_KEY, shutdown, TARGET } from './stub-app';

const RUN = join(REPO, 'target', 'e2e-run', `plugins-${Date.now()}`);
const WATCHED = join(RUN, 'Mikroskop');
const PACKAGE = join(RUN, 'example.mivia-plugin');
const LOCAL = join(RUN, 'appdata');
const MODEL = '00000009-0000-4000-8000-000000000001';
const PLUGIN_PORT = 9334;

function pack(): void {
	const source = join(RUN, 'source');
	const example = join(REPO, 'crates', 'plugin', 'example');
	mkdirSync(source, { recursive: true });
	cpSync(join(example, 'plugin.json'), join(source, 'plugin.json'));
	cpSync(join(example, 'ui'), join(source, 'ui'), { recursive: true });
	cpSync(join(TARGET, 'mivia-plugin-example.exe'), join(source, 'mivia-plugin-example.exe'));
	const packed = spawnSync(join(TARGET, 'examples', 'pack.exe'), [source, PACKAGE]);
	expect(packed.status, packed.stderr?.toString()).toBe(0);
}

function found(folder: string, name: string): string[] {
	try {
		return (readdirSync(folder, { recursive: true }) as string[]).filter((path) => path.endsWith(name));
	} catch {
		return [];
	}
}

const exported = () => found(LOCAL, 'last-export.csv').map((path) => join(LOCAL, path));

async function publishResults(origin: string): Promise<number> {
	const headers = { authorization: STUB_KEY };
	const listed = await fetch(`${origin}/api/v2/jobs?modelId=${MODEL}&page=1`, { headers });
	const jobs = ((await listed.json()) as { data: { id: string }[] }).data;
	for (const { id } of jobs) {
		const results = [{ type: 'data-table', data: [{ label: 'GRAIN_MEAN', unit: 'um', value: 12.5 }] }];
		await fetch(`${origin}/__stub/result`, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({ job_id: id, results }),
		});
	}
	return jobs.length;
}

async function pluginWindow(): Promise<{ browser: Browser; page: Page }> {
	let browser: Browser | undefined;
	let page: Page | undefined;
	await expect
		.poll(
			async () => {
				browser ??= await chromium.connectOverCDP(`http://127.0.0.1:${PLUGIN_PORT}`).catch(() => undefined);
				page = browser?.contexts()[0]?.pages()[0];
				return page !== undefined;
			},
			{ timeout: 30_000, intervals: [250] },
		)
		.toBe(true);
	if (!(browser && page)) {
		throw new Error('the plugin window did not open');
	}
	return { browser, page };
}

test.describe
	.serial('a plugin in the real app', () => {
		let running: Running;

		test.beforeAll(async () => {
			mkdirSync(WATCHED, { recursive: true });
			pack();
			running = await launch({
				LOCALAPPDATA: LOCAL,
				MIVIA_E2E_ACCESS_KEY: STUB_KEY,
				MIVIA_E2E_ACCOUNT_ID: 'stub-account',
				MIVIA_E2E_FOLDER: WATCHED,
				MIVIA_E2E_MODEL: MODEL,
				MIVIA_E2E_QUIET_SECS: '5',
				MIVIA_E2E_PLUGIN: PACKAGE,
			});
		});

		test.afterAll(async () => {
			await shutdown(running);
		});

		test('it is installed from Settings after its capabilities were shown', async () => {
			const { page } = running;
			await page.getByRole('link', { name: 'Settings' }).click({ timeout: 30_000 });
			await page.getByRole('link', { name: 'Plugins' }).click();
			await expect(page.getByText('No plugin is installed.')).toBeVisible();
			await page.getByRole('button', { name: 'Install from file' }).click();
			const dialog = page.getByRole('dialog', { name: 'Install Example plugin?' });
			await expect(dialog.getByText('Save images to watched folders')).toBeVisible();
			await dialog.getByRole('button', { name: 'Install', exact: true }).click();
			await expect(page.getByText('Version 1.0.0')).toBeVisible();
		});

		test('its window saves an image that the app analyzes, and the finished series is exported', async () => {
			test.setTimeout(180_000);
			await running.page.getByRole('button', { name: 'Open Example plugin' }).click();
			const { browser, page } = await pluginWindow();
			await expect(page.getByRole('status')).toContainText('Connected to MiViA Desktop');
			await expect(page.getByLabel('Watched folder')).toContainText('Mikroskop');

			const secret = await page.evaluate(() =>
				(
					window as unknown as { __TAURI_INTERNALS__: { invoke: (name: string) => Promise<unknown> } }
				).__TAURI_INTERNALS__
					.invoke('list_folders')
					.then(() => 'allowed')
					.catch(String),
			);
			expect(secret).toContain('not allowed');

			await page.getByRole('button', { name: 'Save a test image' }).click();
			await expect(page.getByRole('status')).toHaveText('Saved example-1.png');
			expect(found(WATCHED, 'example-1.png')).toHaveLength(1);
			await browser.close();

			await expect.poll(() => publishResults(running.origin), { timeout: 60_000 }).toBe(1);
			await expect.poll(exported, { timeout: 90_000 }).toHaveLength(1);
			const [file] = exported();
			expect(readFileSync(file ?? '', 'utf8')).toContain('"example-1.png";');
			expect(readFileSync(file ?? '', 'utf8')).toContain('"um";"12.5"');
		});

		test('its menu entry runs on a series and it can be removed', async () => {
			const { page } = running;
			for (const file of exported()) {
				rmSync(file);
			}
			await page.getByRole('link', { name: 'History' }).click();
			await page.getByRole('button', { name: 'More actions' }).first().click();
			await page.getByRole('menuitem', { name: 'Export results' }).click();
			await expect.poll(exported, { timeout: 30_000 }).toHaveLength(1);

			await page.getByRole('button', { name: 'More actions' }).first().click();
			await page.getByRole('menuitem', { name: 'Open in Example plugin' }).click();
			const { browser, page: plugin } = await pluginWindow();
			const image = plugin.getByRole('img', { name: 'Start of the series' });
			await expect(image).toBeVisible();
			await expect.poll(() => image.evaluate((shown: HTMLImageElement) => shown.naturalWidth)).toBe(256);
			await browser.close();

			await page.getByRole('link', { name: 'Settings' }).click();
			await page.getByRole('link', { name: 'Plugins' }).click();
			await page.getByRole('button', { name: 'Remove Example plugin' }).click();
			await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click();
			await expect(page.getByText('No plugin is installed.')).toBeVisible();
			expect(found(join(LOCAL), 'mivia-plugin-example.exe')).toHaveLength(0);
		});
	});
