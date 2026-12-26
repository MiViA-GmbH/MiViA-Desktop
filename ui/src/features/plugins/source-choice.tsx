import { Group, Radio, Stack, Text } from '@mantine/core';
import { useTranslation } from 'react-i18next';

import type { PluginView, SourceOffer } from '../../shared/ipc/bindings';

const FOLDER = 'folder';

export type Source = { plugin: PluginView; offer: SourceOffer };

export function sourcesOf(plugins: PluginView[]): Source[] {
	return plugins.flatMap((plugin) => plugin.sources.map((offer) => ({ plugin, offer })));
}

function keyOf({ plugin, offer }: Source): string {
	return `${plugin.id}/${offer.id}`;
}

type SourceChoiceProps = { sources: Source[]; chosen: Source | null; onChange: (source: Source | null) => void };

export function SourceChoice({ sources, chosen, onChange }: SourceChoiceProps) {
	const { t } = useTranslation();
	const options = [
		{ key: FOLDER, title: t('desktop.addFolder.page.thisPc'), text: t('desktop.addFolder.page.thisPcHint') },
		...sources.map((source) => ({ key: keyOf(source), title: source.offer.title, text: source.plugin.name })),
	];
	return (
		<Radio.Group
			aria-label={t('desktop.addFolder.page.source')}
			onChange={(value) => onChange(sources.find((source) => keyOf(source) === value) ?? null)}
			value={chosen ? keyOf(chosen) : FOLDER}
		>
			<Stack gap="xs">
				{options.map(({ key, title, text }) => (
					<Radio.Card key={key} px="sm" py="xs" value={key}>
						<Group align="flex-start" gap="sm" wrap="nowrap">
							<Radio.Indicator mt={2} />
							<Stack gap={2}>
								<Text fw={600} size="sm">
									{title}
								</Text>
								{text !== title && (
									<Text c="stone.7" size="xs">
										{text}
									</Text>
								)}
							</Stack>
						</Group>
					</Radio.Card>
				))}
			</Stack>
		</Radio.Group>
	);
}
