import { Text } from '@mantine/core';
import type { ReactNode } from 'react';

import { PLOT } from './plot';

const WIDTH = 560;
const HEIGHT = 300;

type ChartFrameProps = {
	title: string;
	xLabel: string;
	yLabel: string;
	plotHeight: number;
	gridLines: { y: number; text: string }[];
	children: ReactNode;
};

export function ChartFrame({ title, xLabel, yLabel, plotHeight, gridLines, children }: ChartFrameProps) {
	const middle = PLOT.top + plotHeight / 2;
	return (
		<figure style={{ margin: 0, maxWidth: WIDTH, color: 'var(--mantine-color-stone-7)' }}>
			<Text fw={600} size="sm">
				{title}
			</Text>
			<svg aria-label={title} role="img" style={{ width: '100%', height: 'auto' }} viewBox={`0 0 ${WIDTH} ${HEIGHT}`}>
				<title>{title}</title>
				{gridLines.map(({ y, text }) => (
					<g key={y}>
						<line stroke="currentColor" strokeOpacity={0.15} x1={PLOT.left} x2={PLOT.left + PLOT.width} y1={y} y2={y} />
						<text fill="currentColor" fontSize={11} textAnchor="end" x={PLOT.left - 6} y={y + 4}>
							{text}
						</text>
					</g>
				))}
				{children}
				<text fill="currentColor" fontSize={12} textAnchor="middle" x={PLOT.left + PLOT.width / 2} y={HEIGHT - 4}>
					{xLabel}
				</text>
				<text
					fill="currentColor"
					fontSize={12}
					textAnchor="middle"
					transform={`rotate(-90 12 ${middle})`}
					x={12}
					y={middle}
				>
					{yLabel}
				</text>
			</svg>
		</figure>
	);
}
