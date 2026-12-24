import { Group, Text } from '@mantine/core';

import { keyed, type LegendEntry } from './results';
import { Swatch } from './swatch';
import { useLabel } from './use-label';

export function Legend({ entries }: { entries: LegendEntry[] }) {
	const label = useLabel();
	if (entries.length === 0) {
		return null;
	}
	return (
		<Group component="ul" gap="sm" m={0} p={0} style={{ listStyle: 'none' }}>
			{keyed(entries).map(({ id, item }) => (
				<Group component="li" gap={6} key={id} wrap="nowrap">
					<Swatch color={item.color} />
					<Text size="sm">{label(item.label)}</Text>
				</Group>
			))}
		</Group>
	);
}
