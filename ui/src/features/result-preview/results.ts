export type MessageResult = {
	type: 'message';
	label?: string;
	data?: { title: string; content: string; status: 'info' | 'warning' | 'error' };
};
export type LegendEntry = { label: string; color: string };
export type ImageResult = { type: 'image'; label?: string; filename: string; legend?: unknown };
export type BarChartResult = {
	type: 'bar-chart';
	keys: string[];
	data: { label: string; color: string; [key: string]: string | number }[];
	xLabel?: string;
	yLabels?: string[];
};
export type DataTableResult = {
	type: 'data-table';
	data: {
		label: string;
		labelTooltip?: string;
		value: number | string;
		unit?: string;
		group?: string;
		color?: string;
	}[];
};
export type MultiColumnTableResult = {
	type: 'multi-column-table';
	label?: string;
	headers?: string[];
	units?: (string | null)[];
	unit?: (string | null)[];
	data: (string | number | null)[][];
	rowColors?: (string | null)[];
};
export type HistogramResult = {
	type: 'histogram';
	label?: string;
	xLabel?: string;
	yLabel?: string;
	unit?: string;
	data: { x: number | string | [number, number]; y: number; color: string }[];
};
export type XySeries = {
	label: string;
	mode: 'line' | 'points' | 'line+points';
	color?: string;
	pointSize?: number | number[];
	x: number[];
	y: number[];
};
export type DrawableSeries = XySeries & { color: string; pointSize: number[] };
export type XyChartResult = {
	type: 'xy-chart';
	label: string;
	xLabel: string;
	yLabel: string;
	xUnit?: string;
	yUnit?: string;
	series: XySeries[];
};
export type Result =
	| MessageResult
	| ImageResult
	| BarChartResult
	| DataTableResult
	| MultiColumnTableResult
	| HistogramResult
	| XyChartResult;

export function parseResults(json: string | null): Result[] {
	if (json === null) {
		return [];
	}
	try {
		const parsed: unknown = JSON.parse(json);
		if (!Array.isArray(parsed)) {
			return [];
		}
		return parsed.filter((item) => typeof item === 'object' && item !== null);
	} catch {
		return [];
	}
}

export function ofType<T extends Result['type']>(results: Result[], type: T): Extract<Result, { type: T }>[] {
	return results.filter((result): result is Extract<Result, { type: T }> => result.type === type);
}

export function roundValue(value: number | string): string {
	return typeof value === 'string' ? value : String(Math.round(value * 100) / 100);
}

export function xText(x: number | string | [number, number]): string {
	if (Array.isArray(x)) {
		return `${roundValue(x[0])}-${roundValue(x[1])}`;
	}
	return roundValue(x);
}

export function groupItems<T extends { group?: string }>(items: T[]): { group: string | undefined; items: T[] }[] {
	const groups = new Map<string | undefined, T[]>();
	for (const item of items) {
		groups.set(item.group, [...(groups.get(item.group) ?? []), item]);
	}
	return [...groups].map(([group, members]) => ({ group, items: members }));
}

export function keyed<T>(items: T[]): { id: string; item: T }[] {
	return items.map((item, position) => ({ id: String(position), item }));
}

export function isHexColor(value: unknown): value is string {
	return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value);
}

function isLegendEntry(value: unknown): value is LegendEntry {
	const entry = value as Partial<LegendEntry> | null;
	return typeof entry?.label === 'string' && entry.label !== '' && isHexColor(entry.color);
}

export function drawableLegend(legend: unknown): LegendEntry[] {
	const entries: unknown[] = Array.isArray(legend) ? legend : [];
	return entries.filter(isLegendEntry);
}

const SERIES_COLORS = ['#15767f', '#e8590c', '#49a944', '#7048e8', '#c2255c', '#1c7ed6'];
const POINT_SIZE = 4;

function pointSizes({ pointSize = POINT_SIZE, x }: XySeries): number[] {
	if (typeof pointSize === 'number') {
		return x.map(() => pointSize);
	}
	return pointSize;
}

export function drawableSeries({ series }: XyChartResult): DrawableSeries[] {
	return series
		.map((item, index) => {
			return {
				...item,
				color: item.color ?? SERIES_COLORS[index % SERIES_COLORS.length] ?? '',
				pointSize: pointSizes(item),
			};
		})
		.filter(({ x, y, pointSize }) => x.length > 0 && x.length === y.length && x.length === pointSize.length);
}

export function valueRange(lists: number[][]): [number, number] {
	let min = Number.POSITIVE_INFINITY;
	let max = Number.NEGATIVE_INFINITY;
	for (const value of lists.flat()) {
		min = Math.min(min, value);
		max = Math.max(max, value);
	}
	return min === max ? [min - 1, max + 1] : [min, max];
}
