import { spawnSync } from 'node:child_process';

const run = (program, args) => {
	const result = spawnSync(program, args, { stdio: 'inherit', shell: process.platform === 'win32' });
	if (result.status !== 0) {
		process.exit(result.status ?? 1);
	}
};

run('pnpm', ['--filter', '@mivia-desktop/ui', 'build']);
run('cargo', ['build', '-p', 'mivia-desktop', '--profile', 'e2e', '--features', 'custom-protocol,e2e', '--locked']);
run('cargo', ['build', '-p', 'mivia-stub', '--profile', 'e2e', '--locked']);
run('cargo', ['build', '-p', 'mivia-plugin-example', '--bins', '--examples', '--profile', 'e2e', '--locked']);
const args = process.argv.slice(2);
if (args[0] !== '--build-only') {
	run('pnpm', ['--filter', '@mivia-desktop/ui', 'e2e', ...args]);
}
