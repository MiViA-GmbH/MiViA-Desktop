import { describe, expect, it } from 'vitest';

import {
	drawableLegend,
	drawableSeries,
	groupItems,
	ofType,
	parseResults,
	roundValue,
	valueRange,
	type XySeries,
	xText,
} from './results';

describe('parseResults', () => {
	it('keeps objects and drops everything else', () => {
		expect(parseResults('[{"type":"message","label":""},3,null]')).toEqual([{ type: 'message', label: '' }]);
	});

	it('gives nothing for missing or broken input', () => {
		expect(parseResults(null)).toEqual([]);
		expect(parseResults('{')).toEqual([]);
		expect(parseResults('{"type":"image"}')).toEqual([]);
	});
});

describe('ofType', () => {
	it('selects by type', () => {
		const results = parseResults('[{"type":"image","filename":"a.png"},{"type":"raw-feature"}]');
		expect(ofType(results, 'image')).toHaveLength(1);
	});
});

describe('values', () => {
	it('rounds to two places without trailing zeros', () => {
		expect(roundValue(19.405757)).toBe('19.41');
		expect(roundValue(3)).toBe('3');
		expect(roundValue('<1')).toBe('<1');
	});

	it('writes ranges', () => {
		expect(xText([1.04, 2.5])).toBe('1.04-2.5');
	});

	it('groups in order of first appearance', () => {
		const groups = groupItems([{ group: 'b' }, {}, { group: 'b' }]);
		expect(groups.map((g) => [g.group, g.items.length])).toEqual([
			['b', 2],
			[undefined, 1],
		]);
	});
});

describe('drawableLegend', () => {
	it('drops entries without a label or a hex colour', () => {
		const good = { label: 'ferrite', color: '#4C9a7a' };
		expect(drawableLegend([good, { label: '', color: '#000000' }, { label: 'x', color: 'red' }, null])).toEqual([good]);
		expect(drawableLegend(undefined)).toEqual([]);
	});
});

describe('xy-chart', () => {
	const chart = (series: XySeries[]) =>
		drawableSeries({ type: 'xy-chart', label: 'a', xLabel: 'x', yLabel: 'y', series });

	it('fills in the colour of the series position and the point size', () => {
		const line: XySeries = { label: 'a', mode: 'line', x: [1, 2], y: [3, 4] };
		const drawn = chart([{ ...line, x: [] }, line, { ...line, color: '#000000', pointSize: [1, 2] }]);
		expect(drawn.map(({ color, pointSize }) => [color, pointSize])).toEqual([
			['#e8590c', [4, 4]],
			['#000000', [1, 2]],
		]);
	});

	it('drops series whose lengths differ', () => {
		expect(chart([{ label: 'a', mode: 'points', x: [1], y: [] }])).toEqual([]);
		expect(chart([{ label: 'a', mode: 'points', x: [1], y: [1], pointSize: [1, 2] }])).toEqual([]);
	});

	it('spans all series and widens a flat range', () => {
		expect(valueRange([[3, -1], [7]])).toEqual([-1, 7]);
		expect(valueRange([[5, 5]])).toEqual([4, 6]);
	});
});
