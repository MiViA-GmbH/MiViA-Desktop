import { useQuery } from '@tanstack/react-query';
import { lazy, Suspense } from 'react';

import { oneOffQuery } from '../../entities/one-off/queries';

const OneOffDialog = lazy(() =>
	import('../../features/one-off/one-off-dialog').then((module) => ({ default: module.OneOffDialog })),
);

export function OneOffHost() {
	const view = useQuery(oneOffQuery).data;
	if (!view) {
		return null;
	}
	return (
		<Suspense>
			<OneOffDialog view={view} />
		</Suspense>
	);
}
