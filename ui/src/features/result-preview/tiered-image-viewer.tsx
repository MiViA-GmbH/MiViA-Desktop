import { ActionIcon } from '@mantine/core';
import { useElementSize } from '@mantine/hooks';
import { ICON_STROKE } from '@mivia-ai/theme';
import { IconArrowsMaximize, IconMinus, IconPlus } from '@tabler/icons-react';
import { type RefObject, useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { type ReactZoomPanPinchRef, TransformComponent, TransformWrapper } from 'react-zoom-pan-pinch';

import classes from './tiered-image-viewer.module.css';
import { DISPLAY_EDGE, fitSize, maxZoom, needsView, type Size, VIEW_EDGE } from './viewport';

type ViewerProps = {
	display: string;
	view: string | null;
	width: number;
	height: number;
	caption: string;
	onMaxZoom: (tier: number) => void;
};

const ZOOM_STEP = 1.5;
const WHEEL_SHARE = 0.0022;
const INSTANT = {
	autoAlignment: { animationTime: 0, sizeX: 0, sizeY: 0 },
	doubleClick: { disabled: true },
	keyboard: { disabled: false, animationTime: 0 },
	panning: { velocityDisabled: true, allowMiddleClickPan: false, allowRightClickPan: false },
	zoomAnimation: { disabled: true },
} as const;

function useTier(display: string, view: string | null, wanted: boolean): string {
	const [ready, setReady] = useState(false);
	useEffect(() => {
		if (!wanted || !view || ready) {
			return undefined;
		}
		let live = true;
		const picture = new Image();
		picture.src = view;
		picture.decode().then(
			() => live && setReady(true),
			() => undefined,
		);
		return () => {
			live = false;
		};
	}, [wanted, view, ready]);
	return ready && view ? view : display;
}

type ControlsProps = { zoom: number; max: number; controls: RefObject<ReactZoomPanPinchRef | null> };

function Controls({ zoom, max, controls }: ControlsProps) {
	const { t } = useTranslation();
	return (
		<div className={classes.controls}>
			<ActionIcon
				aria-label={t('desktop.preview.zoomOut')}
				disabled={zoom <= 1}
				onClick={() => controls.current?.zoomOut(zoom - zoom / ZOOM_STEP, 0)}
				variant="default"
			>
				<IconMinus size={16} stroke={ICON_STROKE} />
			</ActionIcon>
			<ActionIcon
				aria-label={t('desktop.preview.zoomIn')}
				disabled={zoom >= max}
				onClick={() => controls.current?.zoomIn(zoom * ZOOM_STEP - zoom, 0)}
				variant="default"
			>
				<IconPlus size={16} stroke={ICON_STROKE} />
			</ActionIcon>
			<ActionIcon
				aria-label={t('desktop.preview.zoomFit')}
				disabled={zoom <= 1}
				onClick={() => controls.current?.resetTransform(0)}
				variant="default"
			>
				<IconArrowsMaximize size={16} stroke={ICON_STROKE} />
			</ActionIcon>
		</div>
	);
}

export function TieredImageViewer({ display, view, width, height, caption, onMaxZoom }: ViewerProps) {
	const { t } = useTranslation();
	const { ref, width: boxWidth, height: boxHeight } = useElementSize();
	const controls = useRef<ReactZoomPanPinchRef>(null);
	const [zoom, setZoom] = useState(1);
	const image: Size = { width, height };
	const ratio = window.devicePixelRatio;
	const fit = fitSize({ width: boxWidth, height: boxHeight }, image);
	const max = fit.width > 0 ? maxZoom(fit.width, ratio, image, view !== null) : 1;
	const src = useTier(display, view, needsView(fit.width, zoom, ratio, image));
	const zoomed = (scale: number) => {
		setZoom(scale);
		if (max > 1 && scale >= max) {
			onMaxZoom(view ? VIEW_EDGE : DISPLAY_EDGE);
		}
	};
	return (
		<section aria-label={t('desktop.preview.viewer')} className={classes.viewer} data-zoomed={zoom > 1} ref={ref}>
			{fit.width > 0 && (
				<TransformWrapper
					{...INSTANT}
					centerOnInit
					centerZoomedOut
					maxScale={max}
					onTransform={(_, state) => zoomed(state.scale)}
					ref={controls}
					wheel={{ step: zoom * WHEEL_SHARE }}
				>
					<TransformComponent
						wrapperProps={{ role: 'group', 'aria-label': caption }}
						wrapperStyle={{ width: '100%', height: '100%' }}
					>
						<img
							alt={caption}
							className={classes.picture}
							decoding="async"
							draggable={false}
							src={src}
							style={{ width: fit.width, height: fit.height }}
						/>
					</TransformComponent>
				</TransformWrapper>
			)}
			<Controls controls={controls} max={max} zoom={zoom} />
		</section>
	);
}
