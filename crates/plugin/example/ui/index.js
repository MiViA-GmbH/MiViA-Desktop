const call = (method, payload = null) => window.__TAURI_INTERNALS__.invoke('plugin_call', { method, payload });

const folder = document.querySelector('#folder');
const capture = document.querySelector('#capture');
const status = document.querySelector('#status');

async function show(work) {
	capture.disabled = true;
	try {
		status.textContent = await work();
	} catch (error) {
		status.textContent = error.message || error.code || String(error);
	}
	capture.disabled = folder.options.length === 0;
}

capture.addEventListener('click', () =>
	show(async () => {
		const saved = await call('capture', { folderId: folder.value });
		return `Saved ${saved.fileName}`;
	}),
);

show(async () => {
	const { appVersion, folders } = await call('overview');
	folder.replaceChildren(...folders.map(({ id, name }) => new Option(name, id)));
	return `Connected to MiViA Desktop ${appVersion}`;
});

const image = document.querySelector('#image');

function showImage(name) {
	image.hidden = !name;
	if (name) {
		image.src = `/own/inbox/${name}`;
	}
}

window.addEventListener('plugin-message', ({ detail }) => {
	if (detail.name === 'chosen') {
		showImage(detail.payload);
	}
});

call('chosen').then(showImage);
