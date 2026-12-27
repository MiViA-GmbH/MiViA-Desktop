export type Size = { width: number; height: number };

export const DISPLAY_EDGE = 2048;
export const VIEW_EDGE = 4096;
const UPSCALE_TOLERANCE = 1.25;

export function fitSize(container: Size, image: Size): Size {
	const scale = Math.min(container.width / image.width, container.height / image.height);
	return { width: image.width * scale, height: image.height * scale };
}

export function tierWidth(image: Size, edge: number): number {
	const longEdge = Math.max(image.width, image.height);
	return (image.width * Math.min(edge, longEdge)) / longEdge;
}

export function needsView(fitWidth: number, zoom: number, ratio: number, image: Size): boolean {
	return fitWidth * zoom * ratio > tierWidth(image, DISPLAY_EDGE) * UPSCALE_TOLERANCE;
}

export function maxZoom(fitWidth: number, ratio: number, image: Size, hasView: boolean): number {
	const largest = tierWidth(image, hasView ? VIEW_EDGE : DISPLAY_EDGE);
	return Math.max(1, Math.floor((largest * UPSCALE_TOLERANCE * 100) / (fitWidth * ratio)) / 100);
}
