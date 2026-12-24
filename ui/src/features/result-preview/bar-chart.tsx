import { ChartFrame } from './chart-frame';
import { PLOT } from './plot';

type Bar = { label: string; value: number; color: string };

type BarChartProps = { title: string; bars: Bar[]; xLabel: string; yLabel: string };

const PLOT_HEIGHT = 206;
const MAX_LABELS = 20;

function shorten(value: number): string {
	return String(Math.round(value * 10) / 10);
}

export function BarChart({ title, bars, xLabel, yLabel }: BarChartProps) {
	const top = Math.max(...bars.map((bar) => bar.value), 0) || 1;
	const bottom = PLOT.top + PLOT_HEIGHT;
	const slot = PLOT.width / Math.max(bars.length, 1);
	const ids = bars.map((bar, position) => `${position}:${bar.label}`);
	const every = Math.ceil(bars.length / MAX_LABELS);
	const y = (value: number) => bottom - (Math.max(value, 0) / top) * PLOT_HEIGHT;
	return (
		<ChartFrame
			gridLines={[0, top / 2, top].map((value) => ({ y: y(value), text: shorten(value) }))}
			plotHeight={PLOT_HEIGHT}
			title={title}
			xLabel={xLabel}
			yLabel={yLabel}
		>
			{bars.map((bar, index) => (
				<g key={ids[index]}>
					<rect
						fill={bar.color}
						height={bottom - y(bar.value)}
						width={slot * 0.8}
						x={PLOT.left + slot * index + slot * 0.1}
						y={y(bar.value)}
					>
						<title>{`${bar.label}: ${shorten(bar.value)}`}</title>
					</rect>
					{index % every === 0 && (
						<text
							fill="currentColor"
							fontSize={11}
							textAnchor="end"
							transform={`rotate(-45 ${PLOT.left + slot * (index + 0.5)} ${bottom + 10})`}
							x={PLOT.left + slot * (index + 0.5)}
							y={bottom + 14}
						>
							{bar.label}
						</text>
					)}
				</g>
			))}
		</ChartFrame>
	);
}
