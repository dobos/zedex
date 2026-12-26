// Sizes of the picture on the page.

/** The smallest size of a pixel. */
export const MIN_SCALE = 1;
/** The largest size of a pixel. */
export const MAX_SCALE = 32;

/**
 * Bring a scale to a whole number that the page can show.
 *
 * @param scale - Wanted size of a pixel.
 * @returns A usable size.
 */
export function getUsableScale(scale: number): number {
    const whole = Number.isFinite(scale) ? Math.floor(scale) : MIN_SCALE;
    return Math.min(MAX_SCALE, Math.max(MIN_SCALE, whole));
}

/**
 * Get the next scale.
 *
 * The steps grow, so that a few of them lead from the smallest to the largest.
 *
 * @param scale - Size of a pixel now.
 * @param direction - 1 for a larger picture, -1 for a smaller one.
 * @returns The new size.
 */
export function changeScale(scale: number, direction: 1 | -1): number {
    const base = direction === 1 ? scale : scale - 1;
    const step = base < 8 ? 1 : base < 16 ? 2 : 4;
    return getUsableScale(scale + direction * step);
}

/**
 * Get the size of a pixel for the style of the page.
 *
 * Displays with enlarged text have several or broken numbers of dots for a unit
 * of the page. Pixels only look equal if each has a whole number of dots.
 *
 * @param scale - Size of a pixel.
 * @param dotRatio - Dots of the display for a unit of the page.
 * @returns The size in units of the page.
 */
export function computeDotScale(scale: number, dotRatio: number): number {
    return Math.max(1, Math.round(scale * dotRatio)) / dotRatio;
}
