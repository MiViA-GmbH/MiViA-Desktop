export function Swatch({ color }: { color: string }) {
	return (
		<svg aria-hidden={true} height={12} style={{ flexShrink: 0 }} viewBox="0 0 12 12" width={12}>
			<circle cx={6} cy={6} fill={color} r={6} />
		</svg>
	);
}
