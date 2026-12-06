// The default zman lines an app shows (the Kitvei Hakodesh app's list, see README "default shown lines"), and how a
// community's primary lines replace them. Presentation defaults only: every line is still computed on request.
import { primaryZmanim, ZMAN_GROUPS } from './communities.js'
import { ZMAN_NAMES, type ZmanName } from './zmanim.js'

/** The common default lines (Ashkenaz). Keep these names stable: apps rely on them. */
export const DEFAULT_SHOWN: readonly ZmanName[] = [
  'chatzotNight', 'alot90', 'misheyakir', 'sunriseTerrain',
  'sofShmaMga90', 'sofShmaGra', 'sofTfillaMga90', 'sofTfillaGra', 'chatzot', 'minchaGedola30',
  'minchaKetana', 'plagAlot90Tzeit645', 'sunsetElevated', 'tzeit18Sun',
]

/** The community a preset follows when none is chosen. */
export const DEFAULT_COMMUNITY = 'ashkenaz'

/** Candle-lighting lines belong to Fridays and the eve of Yom Tov only. */
export function isCandleLine(name: ZmanName): boolean {
  return name.startsWith('candles')
}

/** Opinion groups (for a settings panel and for presetLines), in the library's chronological order. */
const GROUP_OF: Array<[RegExp, string]> = [
  [/^chatzotNight/, 'chatzotNight'], [/^alot/, 'alot'], [/^misheyakir/, 'misheyakir'], [/^sunrise/, 'sunrise'],
  [/^sofShma/, 'sofShma'], [/^sofTfilla/, 'sofTfilla'], [/^chatzot/, 'chatzot'], [/^minchaGedola/, 'minchaGedola'],
  [/^minchaKetana/, 'minchaKetana'], [/^plag/, 'plag'], [/^candles/, 'candles'], [/^sunset/, 'sunset'],
  [/^beinHashmashot|^bh/, 'beinHashmashot'], [/^tzeitRt/, 'tzeitRt'], [/^tzeit/, 'tzeit'],
]

/** The opinion group of a zman line ('alot', 'sofShma', ...; 'other' for none). */
export function opinionGroup(name: string): string {
  return GROUP_OF.find(([re]) => re.test(name))?.[1] ?? 'other'
}

/** [group, lines] in library order. */
export const OPINION_GROUP_LIST: ReadonlyArray<readonly [string, readonly ZmanName[]]> = (() => {
  const map = new Map<string, ZmanName[]>()
  for (const n of ZMAN_NAMES) {
    const g = opinionGroup(n)
    if (!map.has(g)) map.set(g, [])
    map.get(g)!.push(n)
  }
  return [...map]
})()

/**
 * A preset's lines: the default list, where each of the community's [primary] lines takes the place of that zman's
 * default lines, unless the default already shows it (then that zman stays as it is). In library order.
 */
export function presetLines(primary: readonly ZmanName[]): ZmanName[] {
  const lines = new Set<ZmanName>(DEFAULT_SHOWN)
  for (const name of primary) {
    if (lines.has(name)) continue
    const group = opinionGroup(name)
    for (const l of [...lines]) if (opinionGroup(l) === group) lines.delete(l)
    lines.add(name)
  }
  return ZMAN_NAMES.filter((n) => lines.has(n))
}

/**
 * The lines to show by default for [communityId] (undefined: DEFAULT_COMMUNITY; null: no community, the general
 * lines) at [placeId] (candle lighting follows the place's custom when the community has none).
 */
export async function defaultShownZmanim(communityId?: string | null, placeId?: number): Promise<ZmanName[]> {
  const groups = await primaryZmanim(communityId === undefined ? DEFAULT_COMMUNITY : communityId, placeId)
  return presetLines(ZMAN_GROUPS.map((g) => groups[g]).filter((n): n is ZmanName => !!n))
}
