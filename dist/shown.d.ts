import { type ZmanName } from './zmanim.js';
/** The common default lines (Ashkenaz). Keep these names stable: apps rely on them. */
export declare const DEFAULT_SHOWN: readonly ZmanName[];
/** The community a preset follows when none is chosen. */
export declare const DEFAULT_COMMUNITY = "ashkenaz";
/** Candle-lighting lines belong to Fridays and the eve of Yom Tov only. */
export declare function isCandleLine(name: ZmanName): boolean;
/** The opinion group of a zman line ('alot', 'sofShma', ...; 'other' for none). */
export declare function opinionGroup(name: string): string;
/** [group, lines] in library order. */
export declare const OPINION_GROUP_LIST: ReadonlyArray<readonly [string, readonly ZmanName[]]>;
/**
 * A preset's lines: the default list, where each of the community's [primary] lines takes the place of that zman's
 * default lines, unless the default already shows it (then that zman stays as it is). In library order.
 */
export declare function presetLines(primary: readonly ZmanName[]): ZmanName[];
/**
 * The lines to show by default for [communityId] (undefined: DEFAULT_COMMUNITY; null: no community, the general
 * lines) at [placeId] (candle lighting follows the place's custom when the community has none).
 */
export declare function defaultShownZmanim(communityId?: string | null, placeId?: number): Promise<ZmanName[]>;
