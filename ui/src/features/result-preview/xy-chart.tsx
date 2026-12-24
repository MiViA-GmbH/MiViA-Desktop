import { Stack } from '@mantine/core';

import { ChartFrame } from './chart-frame';
import { Legend } from './legend';
import { PLOT } from './plot';
import { type DrawableSeries, drawableSeries, keyed, valueRange, type XyChartResult } from './results';
import { useLabel } from './use-label';

const PLOT_HEIGHT = 240;

type Scale = (value: number) => number;

function tick(value: number): string {
	return String(Number(value.toPrecision(3)));
}

function linePath({ x, y }: DrawableSeries, scaleX: Scale, scaleY: Scale): string {
	return x.map((value, index) => `${index === 0 ? 'M' : 'L'}${scaleX(value)} ${scaleY(y[index] ?? 0)}`).join('');
}

function pointPath({ x, y, pointSize }: DrawableSeries, scaleX: Scale, scaleY: Scale): string {
	return x
		.map((value, index) => {
			const size = pointSize[index] ?? 0;
			const r = size / 2;
			return `M${scaleX(value) - r} ${scaleY(y[index] ?? 0)}a${r} ${r} 0 1 0 ${size} 0a${r} ${r} 0 1 0 ${-size} 0`;
		})
		.join('');
}

export function XyChart({ result }: { result: XyChartResult }) {
	const label = useLabel();
	const series = drawableSeries(result);
	if (series.length === 0) {
		throw new Error('xy-chart without a drawable series');
	}
	const axis = (name: string, unit?: string) => (unit ? `${label(name)} [${label(unit)}]` : label(name));
	const [minX, maxX] = valueRange(series.map(({ x }) => x));
	const [minY, maxY] = valueRange(series.map(({ y }) => y));
	const bottom = PLOT.top + PLOT_HEIGHT;
	const scaleX: Scale = (value) => PLOT.left + ((value - minX) / (maxX - minX)) * PLOT.width;
	const scaleY: Scale = (value) => bottom - ((value - minY) / (maxY - minY)) * PLOT_HEIGHT;
	return (
		<Stack gap={4} maw="100%" w={560}>
			<ChartFrame
				gridLines={[minY, (minY + maxY) / 2, maxY].map((value) => ({ y: scaleY(value), text: tick(value) }))}
				plotHeight={PLOT_HEIGHT}
				title={label(result.label)}
				xLabel={axis(result.xLabel, result.xUnit)}
				yLabel={axis(result.yLabel, result.yUnit)}
			>
				{[minX, (minX + maxX) / 2, maxX].map((value) => (
					<text fill="currentColor" fontSize={11} key={value} textAnchor="middle" x={scaleX(value)} y={bottom + 18}>
						{tick(value)}
					</text>
				))}
				{keyed(series).map(({ id, item }) => (
					<g key={id}>
						{item.mode !== 'points' && (
							<path d={linePath(item, scaleX, scaleY)} fill="none" stroke={item.color} strokeWidth={1.75} />
						)}
						{item.mode !== 'line' && <path d={pointPath(item, scaleX, scaleY)} fill={item.color} />}
					</g>
				))}
			</ChartFrame>
			{series.length > 1 && <Legend entries={series} />}
		</Stack>
	);
}
