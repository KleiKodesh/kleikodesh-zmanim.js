import { describe, expect, it } from 'vitest'
import { DEFAULT_SHOWN, defaultShownZmanim, OPINION_GROUP_LIST, opinionGroup, presetLines, ZMAN_NAMES } from '../src/index'
import { useFileAssets } from './helpers'

describe('default shown lines', () => {
  it('are all real zman names, in library order', () => {
    for (const n of DEFAULT_SHOWN) expect(ZMAN_NAMES).toContain(n)
    expect(presetLines([])).toEqual([...DEFAULT_SHOWN].sort((a, b) => ZMAN_NAMES.indexOf(a) - ZMAN_NAMES.indexOf(b)))
  })
  it('every line is in exactly one opinion group', () => {
    expect(OPINION_GROUP_LIST.flatMap(([, l]) => l)).toHaveLength(ZMAN_NAMES.length)
    expect(opinionGroup('tzeitRt72')).toBe('tzeitRt')
    expect(opinionGroup('tzeit18Sun')).toBe('tzeit')
    expect(opinionGroup('chatzotFixedLocal')).toBe('chatzot')
    expect(opinionGroup('chatzotNight')).toBe('chatzotNight')
  })
  it("a community line replaces that group's defaults, unless already shown", () => {
    const lines = presetLines(['sofShmaMga', 'tzeit7083'])
    expect(lines).toContain('sofShmaMga')
    expect(lines).not.toContain('sofShmaMga90')
    expect(lines).not.toContain('sofShmaGra')
    expect(lines).toContain('tzeit7083')
    expect(lines).not.toContain('tzeit18Sun')
    expect(presetLines(['sofShmaGra'])).toEqual(presetLines([]))
  })
  it('defaultShownZmanim: Ashkenaz by default, candles from the place', async () => {
    useFileAssets()
    const jerusalem = await defaultShownZmanim(undefined, 1)
    expect(jerusalem.some((n) => n.startsWith('candles'))).toBe(true)
    expect(await defaultShownZmanim(null)).toEqual(presetLines([]))
  })
})
